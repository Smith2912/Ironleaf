//! Original bounded chunk rendering helpers; no authentication or output grant.
use std::sync::Arc;

#[cfg(feature = "shared-snapshot-renderer")]
use crate::edit_owner::MAXIMUM_STAGED_WORLD_ENTRIES;
use crate::{
    edit_owner::ChunkEditor,
    section_projection::{ProjectionCredits, ProjectionError, StateRegistryMap},
};
#[cfg(feature = "shared-snapshot-renderer")]
use ironleaf_java::core_profile::CandidateCoreProfile;
use ironleaf_java::{
    chunk_semantics::{
        ChunkGeometry, LightInput, MAXIMUM_SEMANTIC_BYTES, SemanticError, SemanticLimits,
        encode_heightmaps, encode_light, encode_uniform_light, pack_heightmap,
    },
    core_profile::{CoreProfileError, ScopedId},
    section_wire::{
        DIRECT_BIOME_BITS, DIRECT_BLOCK_BITS, FiniteBlockCatalogue, MAXIMUM_FINITE_SECTION_BYTES,
        MAXIMUM_FINITE_STATES, SectionData, SectionError, SectionInput, SectionLimits,
        decode_vanilla_section, encode_biome_palette, encode_section, encode_vanilla_biomes,
        encode_vanilla_section,
    },
};
use ironleaf_model::{
    BlockEntityRecord, BlockEntityTypeId, BlockPos, BlockState, ChunkPos, DimensionGeometry,
    VanillaBlockState,
    blocks::{
        self, block_entity_type_name, block_meta, is_air, luminance, opacity, state_to_block,
    },
};
use ironleaf_nbt::{NbtLimits, RootMode, parse_exact};
use ironleaf_wire::{
    WireError,
    frame::{FrameLimits, encode_compressed},
    primitive::{decode_varint, encode_varint},
};
use ironleaf_world::{
    CHUNK_SECTION_COUNT, ChunkSectionView, ChunkSnapshot, ChunkStore, SnapshotCaptureError,
    chunk_light::{BlockLightProps, ChunkLightData, vanilla_light_shape_props},
    chunk_position,
};

pub const MAXIMUM_CHUNK_BYTES: usize = 131_072;
pub const MAXIMUM_VANILLA_CHUNK_BYTES: usize = 524_288;
pub const MAX_VANILLA_CHUNK_BLOCK_ENTITIES: usize = 4096;
pub const CHUNK_CELLS: usize = 98_304;
pub const CHUNK_COMPARISONS: usize = 196_608;
pub const FINITE_CHUNK_COMPARISONS: usize = CHUNK_CELLS * MAXIMUM_FINITE_STATES;
const MAX_SECTION_WIRE_PALETTE: usize = if MAXIMUM_FINITE_STATES > 64 {
    MAXIMUM_FINITE_STATES
} else {
    64
};
const MAX_FINITE_SECTION_BYTES_CAPACITY: usize =
    4 + (2 + MAX_SECTION_WIRE_PALETTE * 5 + 512 * 8) + (2 + 8 * 5 + 4 * 8);
const REAL_LIGHT_CONTEXT_TAG: u128 = 0x5245_414c_4c49_4748_545f_5631_0000_0001;
const VANILLA_REAL_LIGHT_CONTEXT_TAG: u128 = 0x5641_4e49_4c4c_415f_4c49_4748_5431_0001;
const CHUNK_WITH_LIGHT_PACKET_ID: i32 = 0x2e;
const MAX_CHUNK_BLOCK_ENTITIES: usize = 64;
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
    Wire(WireError),
}
fn varint_length(mut value: usize) -> usize {
    let mut bytes = 1;
    while value >= 128 {
        value >>= 7;
        bytes += 1;
    }
    bytes
}
fn append_varint(output: &mut Vec<u8>, value: i32) {
    let (bytes, length) = encode_varint(value);
    output.extend_from_slice(&bytes[..length]);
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
            block_entity_types: &[],
        },
        credits,
    )
}

pub(crate) struct MappedChunkLimits {
    pub maximum_entries: usize,
    pub maximum_output_bytes: usize,
    pub ground_cover_id: Option<i32>,
    pub leaves_id: Option<i32>,
    pub block_entity_types: &'static [(i32, i32)],
}

fn lookup_block_entity_type(wire_id: i32, mappings: &[(i32, i32)]) -> Option<i32> {
    mappings
        .iter()
        .find(|&&(block_wire_id, _)| block_wire_id == wire_id)
        .map(|&(_, entity_type)| entity_type)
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
    let mut block_entities: Vec<(u8, i16, i32)> = Vec::new();
    let collect_be = !limits.block_entity_types.is_empty();
    let mut last_mapped: Option<(BlockState, i32, i32)> = None;
    for &(pos, state) in &snapshot.entries {
        let y_off = (pos.y + 64) as usize;
        let sec = y_off / 16;
        let idx = (y_off % 16) * 256 + usize::from(pos.z) * 16 + usize::from(pos.x);
        let (id, be_type) = match last_mapped {
            Some((cached_state, cached_id, cached_be)) if cached_state == state => {
                (cached_id, cached_be)
            }
            _ => {
                let id = map
                    .get(state)
                    .ok_or(CandidateChunkError::UnmappedState(state))?
                    .value();
                let be = if collect_be {
                    lookup_block_entity_type(id, limits.block_entity_types).unwrap_or(-1)
                } else {
                    -1
                };
                last_mapped = Some((state, id, be));
                (id, be)
            }
        };
        if be_type >= 0 && block_entities.len() < MAX_CHUNK_BLOCK_ENTITIES {
            let packed_xz = ((pos.x & 15) << 4) | (pos.z & 15);
            block_entities.push((packed_xz, pos.y as i16, be_type));
        }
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
        .try_reserve_exact(24 * MAX_FINITE_SECTION_BYTES_CAPACITY)
        .map_err(|_| CandidateChunkError::AllocationCapacity)?;
    let mut blocks = [default_id; 4096];
    let mut cached_empty_section: Option<(i32, Vec<u8>)> = None;
    let mut cached_biomes: Option<([i32; 64], Vec<u8>)> = None;
    for (section, biomes) in biome_sections.iter().enumerate() {
        let bucket = &section_buckets[section];
        if bucket.is_empty() {
            if !default_is_air {
                update_uniform_heights(section, default_id, &limits, &mut heights);
            }
            encode_single_wire_section(
                default_id,
                biomes,
                catalogue,
                &mut sections,
                &mut cached_empty_section,
                &mut cached_biomes,
            )?;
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
        encode_wire_blocks_direct(
            &blocks,
            biomes,
            catalogue,
            &mut sections,
            &mut cached_biomes,
        )?;
        for &(idx, _) in bucket {
            blocks[usize::from(idx)] = default_id;
        }
    }
    let payload = assemble_chunk_payload(
        snapshot.position,
        limits.maximum_output_bytes,
        &sections,
        &heights,
        &block_entities,
        light,
    )?;
    *credits = staged_credits;
    Ok(payload)
}

/// Project a resident `ChunkEditor` chunk directly from its paletted sections into
/// a cached `Arc<[u8]>` wire payload keyed by `(position, editor.revision())`.
pub(crate) fn render_mapped_editor_chunk(
    editor: &ChunkEditor,
    position: ChunkPos,
    map: &StateRegistryMap,
    catalogue: &FiniteBlockCatalogue,
    biome_sections: &[[i32; 64]; 24],
    limits: MappedChunkLimits,
    credits: &mut ProjectionCredits,
) -> Result<Arc<[u8]>, CandidateChunkError> {
    render_mapped_editor_chunk_with_light_mode(
        editor,
        position,
        map,
        catalogue,
        biome_sections,
        limits,
        None,
        credits,
    )
}

/// Project a resident `ChunkEditor` chunk directly from its paletted sections using
/// real BFS sky + block lighting cached on `editor` by `(position, editor.revision())`.
#[allow(clippy::too_many_arguments, dead_code)]
pub(crate) fn render_mapped_editor_chunk_with_light(
    editor: &ChunkEditor,
    position: ChunkPos,
    map: &StateRegistryMap,
    catalogue: &FiniteBlockCatalogue,
    biome_sections: &[[i32; 64]; 24],
    limits: MappedChunkLimits,
    props_fn: impl Fn(BlockState) -> BlockLightProps,
    credits: &mut ProjectionCredits,
) -> Result<Arc<[u8]>, CandidateChunkError> {
    let mut staged_credits = *credits;
    let context_key = preflight_editor_render(
        editor,
        position,
        map,
        catalogue,
        biome_sections,
        &limits,
        &mut staged_credits,
    )? ^ REAL_LIGHT_CONTEXT_TAG;
    if let Some(cached) = editor.cached_wire_payload_for_context(position, context_key) {
        if cached.len() > limits.maximum_output_bytes {
            return Err(CandidateChunkError::OutputLimit);
        }
        *credits = staged_credits;
        return Ok(cached);
    }
    let light_data =
        editor
            .chunk_light_or_compute(position, props_fn)
            .ok_or(CandidateChunkError::Source(
                SnapshotCaptureError::Unavailable,
            ))?;
    let light_bytes = encode_chunk_light_bytes(&light_data)?;
    let arc_payload = render_editor_sections_and_assemble(
        editor,
        position,
        map,
        catalogue,
        biome_sections,
        &limits,
        &light_bytes,
    )?;
    editor.cache_wire_payload_for_context(position, context_key, Arc::clone(&arc_payload));
    *credits = staged_credits;
    Ok(arc_payload)
}

/// Project a resident `ChunkEditor` chunk using a caller-supplied `ChunkLightData`.
#[allow(clippy::too_many_arguments, dead_code)]
pub(crate) fn render_mapped_editor_chunk_with_supplied_light(
    editor: &ChunkEditor,
    position: ChunkPos,
    map: &StateRegistryMap,
    catalogue: &FiniteBlockCatalogue,
    biome_sections: &[[i32; 64]; 24],
    limits: MappedChunkLimits,
    light: &ChunkLightData,
    credits: &mut ProjectionCredits,
) -> Result<Arc<[u8]>, CandidateChunkError> {
    render_mapped_editor_chunk_with_light_mode(
        editor,
        position,
        map,
        catalogue,
        biome_sections,
        limits,
        Some(light),
        credits,
    )
}

/// Project, real-light, and zlib-compress a resident `ChunkEditor` chunk into a
/// cached `0x2e` wire frame keyed by `(position, editor.revision(), threshold)`.
#[allow(clippy::too_many_arguments, dead_code)]
pub(crate) fn stage_single_editor_chunk_compressed_with_light(
    editor: &ChunkEditor,
    position: ChunkPos,
    map: &StateRegistryMap,
    catalogue: &FiniteBlockCatalogue,
    biome_sections: &[[i32; 64]; 24],
    limits: MappedChunkLimits,
    threshold: usize,
    frame_limits: FrameLimits,
    props_fn: impl Fn(BlockState) -> BlockLightProps,
    credits: &mut ProjectionCredits,
) -> Result<Arc<[u8]>, CandidateChunkError> {
    let mut staged_credits = *credits;
    let context_key = preflight_editor_render(
        editor,
        position,
        map,
        catalogue,
        biome_sections,
        &limits,
        &mut staged_credits,
    )? ^ REAL_LIGHT_CONTEXT_TAG;
    if let Some(cached) = editor.cached_compressed_frame_for_context(
        position,
        threshold,
        context_key,
        limits.maximum_output_bytes,
        frame_limits,
    ) {
        *credits = staged_credits;
        return Ok(cached);
    }
    let mut raw_credits = *credits;
    let raw_payload = render_mapped_editor_chunk_with_light(
        editor,
        position,
        map,
        catalogue,
        biome_sections,
        limits,
        props_fn,
        &mut raw_credits,
    )?;
    let framed = encode_compressed(
        CHUNK_WITH_LIGHT_PACKET_ID,
        &raw_payload,
        threshold,
        frame_limits,
    )
    .map_err(CandidateChunkError::Wire)?;
    let arc_frame: Arc<[u8]> = Arc::from(framed);
    editor.cache_compressed_frame_for_context(
        position,
        threshold,
        context_key,
        raw_payload.len(),
        frame_limits,
        Arc::clone(&arc_frame),
    );
    *credits = raw_credits;
    Ok(arc_frame)
}

#[allow(clippy::too_many_arguments)]
fn render_mapped_editor_chunk_with_light_mode(
    editor: &ChunkEditor,
    position: ChunkPos,
    map: &StateRegistryMap,
    catalogue: &FiniteBlockCatalogue,
    biome_sections: &[[i32; 64]; 24],
    limits: MappedChunkLimits,
    supplied_light: Option<&ChunkLightData>,
    credits: &mut ProjectionCredits,
) -> Result<Arc<[u8]>, CandidateChunkError> {
    let mut staged_credits = *credits;
    let base_context = preflight_editor_render(
        editor,
        position,
        map,
        catalogue,
        biome_sections,
        &limits,
        &mut staged_credits,
    )?;
    let context_key = match supplied_light {
        None => base_context,
        Some(light) => {
            let mut key = base_context ^ REAL_LIGHT_CONTEXT_TAG;
            for mask in light.masks() {
                key =
                    key.wrapping_mul(0x0000_0000_0100_0000_0000_0000_0000_013b) ^ u128::from(mask);
            }
            key
        }
    };
    if supplied_light.is_none()
        && let Some(cached) = editor.cached_wire_payload_for_context(position, context_key)
    {
        if cached.len() > limits.maximum_output_bytes {
            return Err(CandidateChunkError::OutputLimit);
        }
        *credits = staged_credits;
        return Ok(cached);
    }
    let owned_light;
    let light_bytes: &[u8] = match supplied_light {
        None => cached_uniform_light()?,
        Some(light) => {
            owned_light = encode_chunk_light_bytes(light)?;
            &owned_light
        }
    };
    let arc_payload = render_editor_sections_and_assemble(
        editor,
        position,
        map,
        catalogue,
        biome_sections,
        &limits,
        light_bytes,
    )?;
    if supplied_light.is_none() {
        editor.cache_wire_payload_for_context(position, context_key, Arc::clone(&arc_payload));
    }
    *credits = staged_credits;
    Ok(arc_payload)
}

fn preflight_editor_render(
    editor: &ChunkEditor,
    position: ChunkPos,
    map: &StateRegistryMap,
    catalogue: &FiniteBlockCatalogue,
    biome_sections: &[[i32; 64]; 24],
    limits: &MappedChunkLimits,
    staged_credits: &mut ProjectionCredits,
) -> Result<u128, CandidateChunkError> {
    for axis in [position.x, position.z] {
        axis.checked_mul(16)
            .and_then(|base| base.checked_add(15))
            .ok_or(CandidateChunkError::CoordinateOverflow)?;
    }
    let entry_count = editor
        .chunk_entry_count(position)
        .ok_or(CandidateChunkError::Source(
            SnapshotCaptureError::Unavailable,
        ))?;
    if entry_count > limits.maximum_entries {
        return Err(CandidateChunkError::Mapping);
    }
    if editor.chunk_has_extra_entries(position) == Some(true) {
        return Err(CandidateChunkError::SourceOutsideDimension);
    }
    let total_comparisons =
        CHUNK_CELLS
            .checked_mul(map.len())
            .ok_or(CandidateChunkError::Projection(
                ProjectionError::SizeOverflow,
            ))?;
    if staged_credits.cells < CHUNK_CELLS || staged_credits.comparisons < total_comparisons {
        return Err(CandidateChunkError::Projection(ProjectionError::WorkLimit));
    }
    let default_state = editor.default_state();
    let default_id = map
        .get(default_state)
        .ok_or(CandidateChunkError::Projection(
            ProjectionError::UnmappedState(default_state),
        ))?
        .value();
    staged_credits.cells -= CHUNK_CELLS;
    staged_credits.comparisons -= total_comparisons;
    Ok(editor_render_context_key(
        map.len(),
        default_id,
        catalogue,
        biome_sections,
        limits.ground_cover_id,
        limits.leaves_id,
        limits.block_entity_types,
    ))
}

fn render_editor_sections_and_assemble(
    editor: &ChunkEditor,
    position: ChunkPos,
    map: &StateRegistryMap,
    catalogue: &FiniteBlockCatalogue,
    biome_sections: &[[i32; 64]; 24],
    limits: &MappedChunkLimits,
    light: &[u8],
) -> Result<Arc<[u8]>, CandidateChunkError> {
    let section_views = editor
        .chunk_sections(position)
        .ok_or(CandidateChunkError::Source(
            SnapshotCaptureError::Unavailable,
        ))?;
    let mut heights = [[0_u16; 256]; 3];
    let mut sections = Vec::new();
    let mut block_entities = Vec::new();
    sections
        .try_reserve_exact(CHUNK_SECTION_COUNT * MAX_FINITE_SECTION_BYTES_CAPACITY)
        .map_err(|_| CandidateChunkError::AllocationCapacity)?;
    let mut cached_empty_section: Option<(i32, Vec<u8>)> = None;
    let mut cached_biomes: Option<([i32; 64], Vec<u8>)> = None;

    for (section, (view, biomes)) in section_views.iter().zip(biome_sections.iter()).enumerate() {
        encode_section_view_direct(
            section,
            *view,
            biomes,
            map,
            catalogue,
            limits,
            &mut heights,
            &mut sections,
            &mut block_entities,
            &mut cached_empty_section,
            &mut cached_biomes,
        )?;
    }

    let payload = assemble_chunk_payload(
        position,
        limits.maximum_output_bytes,
        &sections,
        &heights,
        &block_entities,
        light,
    )?;
    Ok(Arc::from(payload))
}

pub(crate) fn encode_chunk_light_bytes(
    light: &ChunkLightData,
) -> Result<Vec<u8>, CandidateChunkError> {
    let geometry = ChunkGeometry::new(-64, 384).map_err(CandidateChunkError::Semantic)?;
    encode_light(
        LightInput {
            masks: light.masks(),
            sky: light.sky_arrays(),
            block: light.block_arrays(),
        },
        geometry,
        SemanticLimits {
            maximum_bytes: MAXIMUM_CHUNK_BYTES,
        },
    )
    .map_err(CandidateChunkError::Semantic)
}

fn editor_render_context_key(
    map_len: usize,
    default_id: i32,
    catalogue: &FiniteBlockCatalogue,
    biome_sections: &[[i32; 64]; 24],
    ground_cover_id: Option<i32>,
    leaves_id: Option<i32>,
    block_entity_types: &[(i32, i32)],
) -> u128 {
    let mut hash = 0x6c62_272e_07bb_0142_62b8_2175_6295_c58d_u128;
    let mix = |h: &mut u128, bytes: &[u8]| {
        for &b in bytes {
            *h ^= u128::from(b);
            *h = h.wrapping_mul(0x0000_0000_0100_0000_0000_0000_0000_013b);
        }
    };
    mix(&mut hash, &(map_len as u64).to_le_bytes());
    mix(&mut hash, &default_id.to_le_bytes());
    mix(&mut hash, &catalogue.air().to_le_bytes());
    mix(&mut hash, &catalogue.fluid_id().unwrap_or(-1).to_le_bytes());
    mix(
        &mut hash,
        &catalogue.secondary_fluid_id().unwrap_or(-1).to_le_bytes(),
    );
    for &id in catalogue.ids() {
        mix(&mut hash, &id.to_le_bytes());
    }
    mix(&mut hash, &ground_cover_id.unwrap_or(-1).to_le_bytes());
    mix(&mut hash, &leaves_id.unwrap_or(-1).to_le_bytes());
    mix(&mut hash, &(block_entity_types.len() as u64).to_le_bytes());
    for &(wire_id, be_type) in block_entity_types {
        mix(&mut hash, &wire_id.to_le_bytes());
        mix(&mut hash, &be_type.to_le_bytes());
    }
    for section in biome_sections {
        for &biome in section {
            mix(&mut hash, &biome.to_le_bytes());
        }
    }
    hash
}

fn update_uniform_heights(
    section: usize,
    wire_id: i32,
    limits: &MappedChunkLimits,
    heights: &mut [[u16; 256]; 3],
) {
    let height = ((section + 1) * 16) as u16;
    for slot in &mut heights[0] {
        *slot = (*slot).max(height);
    }
    if limits.ground_cover_id != Some(wire_id) {
        for slot in &mut heights[1] {
            *slot = (*slot).max(height);
        }
        if limits.leaves_id != Some(wire_id) {
            for slot in &mut heights[2] {
                *slot = (*slot).max(height);
            }
        }
    }
}

fn encode_biomes_into(
    biomes: &[i32; 64],
    output: &mut Vec<u8>,
    cached_biomes: &mut Option<([i32; 64], Vec<u8>)>,
) -> Result<(), CandidateChunkError> {
    if let Some((prev_biomes, prev_bytes)) = cached_biomes
        && prev_biomes == biomes
    {
        output.extend_from_slice(prev_bytes);
        return Ok(());
    }
    let first = biomes[0];
    if first >= 0 && biomes.iter().all(|&b| b == first) {
        let start = output.len();
        output.push(0);
        append_varint(output, first);
        *cached_biomes = Some((*biomes, output[start..].to_vec()));
        return Ok(());
    }
    let encoded = encode_biome_palette(
        biomes,
        SectionLimits {
            maximum_bytes: MAXIMUM_FINITE_SECTION_BYTES,
            maximum_cells: 64,
            maximum_comparisons: 64 * 8,
        },
    )
    .map_err(CandidateChunkError::Section)?;
    output.extend_from_slice(&encoded);
    *cached_biomes = Some((*biomes, encoded));
    Ok(())
}

fn encode_single_wire_section(
    wire_id: i32,
    biomes: &[i32; 64],
    catalogue: &FiniteBlockCatalogue,
    sections: &mut Vec<u8>,
    cached_empty_section: &mut Option<(i32, Vec<u8>)>,
    cached_biomes: &mut Option<([i32; 64], Vec<u8>)>,
) -> Result<(), CandidateChunkError> {
    if !catalogue.ids().contains(&wire_id) {
        return Err(CandidateChunkError::Section(SectionError::UnsupportedBlock));
    }
    let is_air = wire_id == catalogue.air();
    if is_air {
        let uniform_biome = biomes
            .iter()
            .all(|&biome| biome == biomes[0])
            .then_some(biomes[0]);
        if let Some(biome) = uniform_biome
            && biome >= 0
            && let Some((cached_biome, cached_bytes)) = cached_empty_section
            && *cached_biome == biome
        {
            sections.extend_from_slice(cached_bytes);
            return Ok(());
        }
    }
    let start = sections.len();
    let nonair: i16 = if is_air { 0 } else { 4096 };
    let fluid_count: i16 = if catalogue.is_fluid(wire_id) { 4096 } else { 0 };
    sections.extend_from_slice(&nonair.to_be_bytes());
    sections.extend_from_slice(&fluid_count.to_be_bytes());
    sections.push(0);
    append_varint(sections, wire_id);
    encode_biomes_into(biomes, sections, cached_biomes)?;
    let section_len = sections.len() - start;
    if section_len > MAXIMUM_FINITE_SECTION_BYTES {
        return Err(CandidateChunkError::OutputLimit);
    }
    if is_air && biomes.iter().all(|&biome| biome == biomes[0]) && biomes[0] >= 0 {
        *cached_empty_section = Some((biomes[0], sections[start..].to_vec()));
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn encode_section_view_direct(
    section: usize,
    view: ChunkSectionView<'_>,
    biomes: &[i32; 64],
    map: &StateRegistryMap,
    catalogue: &FiniteBlockCatalogue,
    limits: &MappedChunkLimits,
    heights: &mut [[u16; 256]; 3],
    sections: &mut Vec<u8>,
    block_entities: &mut Vec<(u8, i16, i32)>,
    cached_empty_section: &mut Option<(i32, Vec<u8>)>,
    cached_biomes: &mut Option<([i32; 64], Vec<u8>)>,
) -> Result<(), CandidateChunkError> {
    let air_id = catalogue.air();
    let collect_be = !limits.block_entity_types.is_empty();
    match view {
        ChunkSectionView::SingleValue(state) => {
            let wire_id = map
                .get(state)
                .ok_or(CandidateChunkError::UnmappedState(state))?
                .value();
            if wire_id != air_id {
                update_uniform_heights(section, wire_id, limits, heights);
            }
            encode_single_wire_section(
                wire_id,
                biomes,
                catalogue,
                sections,
                cached_empty_section,
                cached_biomes,
            )
        }
        ChunkSectionView::Indirect {
            palette,
            bits_per_entry,
            data,
            ..
        } => {
            let bits = usize::from(bits_per_entry);
            let lanes = 64 / bits;
            let mask = (1_u64 << bits) - 1;
            let mut wire_palette = [0_i32; MAX_SECTION_WIRE_PALETTE];
            let mut wire_len = 0_usize;
            let mut remap = [u8::MAX; 256];
            let mut pal_nonair = [false; 256];
            let mut pal_fluid = [false; 256];
            let mut pal_motion = [false; 256];
            let mut pal_no_leaves = [false; 256];
            let mut pal_be = [-1_i32; 256];
            let mut indices = [0_u8; 4096];
            let mut nonair = 0_u16;
            let mut fluid_count = 0_u16;
            let mut cell_idx = 0_usize;

            for &word in data {
                if cell_idx >= 4096 {
                    break;
                }
                let mut w = word;
                let count = (4096 - cell_idx).min(lanes);
                for _ in 0..count {
                    let pal_idx = (w & mask) as usize;
                    w >>= bits;
                    let mut out_idx = remap[pal_idx];
                    if out_idx == u8::MAX {
                        let state = *palette
                            .get(pal_idx)
                            .ok_or(CandidateChunkError::Section(SectionError::PaletteIndex))?;
                        let wire_id = map
                            .get(state)
                            .ok_or(CandidateChunkError::UnmappedState(state))?
                            .value();
                        if !catalogue.ids().contains(&wire_id) {
                            return Err(CandidateChunkError::Section(
                                SectionError::UnsupportedBlock,
                            ));
                        }
                        let wi = match wire_palette[..wire_len]
                            .iter()
                            .position(|&id| id == wire_id)
                        {
                            Some(idx) => idx,
                            None => {
                                if wire_len >= wire_palette.len() {
                                    return Err(CandidateChunkError::Section(
                                        SectionError::PaletteLimit,
                                    ));
                                }
                                let idx = wire_len;
                                wire_palette[idx] = wire_id;
                                wire_len += 1;
                                idx
                            }
                        };
                        out_idx = wi as u8;
                        remap[pal_idx] = out_idx;
                        let is_nonair = wire_id != air_id;
                        pal_nonair[pal_idx] = is_nonair;
                        pal_fluid[pal_idx] = catalogue.is_fluid(wire_id);
                        pal_motion[pal_idx] = is_nonair && limits.ground_cover_id != Some(wire_id);
                        pal_no_leaves[pal_idx] =
                            pal_motion[pal_idx] && limits.leaves_id != Some(wire_id);
                        if collect_be {
                            pal_be[pal_idx] =
                                lookup_block_entity_type(wire_id, limits.block_entity_types)
                                    .unwrap_or(-1);
                        }
                    }
                    if pal_fluid[pal_idx] {
                        fluid_count += 1;
                    }
                    if pal_nonair[pal_idx] {
                        nonair += 1;
                        let height = (section * 16 + (cell_idx >> 8) + 1) as u16;
                        let column = cell_idx & 255;
                        heights[0][column] = heights[0][column].max(height);
                        if pal_motion[pal_idx] {
                            heights[1][column] = heights[1][column].max(height);
                            if pal_no_leaves[pal_idx] {
                                heights[2][column] = heights[2][column].max(height);
                            }
                        }
                    }
                    if pal_be[pal_idx] >= 0 && block_entities.len() < MAX_CHUNK_BLOCK_ENTITIES {
                        let packed_xz =
                            (((cell_idx & 15) as u8) << 4) | (((cell_idx >> 4) & 15) as u8);
                        let y = (section as i16) * 16 + ((cell_idx >> 8) as i16) - 64;
                        block_entities.push((packed_xz, y, pal_be[pal_idx]));
                    }
                    indices[cell_idx] = out_idx;
                    cell_idx += 1;
                }
            }
            emit_wire_section(
                nonair,
                fluid_count,
                &wire_palette[..wire_len],
                &indices,
                biomes,
                sections,
                cached_biomes,
            )
        }
        ChunkSectionView::Direct { data, .. } => {
            let mut wire_palette = [0_i32; MAX_SECTION_WIRE_PALETTE];
            let mut wire_len = 0_usize;
            let mut indices = [0_u8; 4096];
            let mut nonair = 0_u16;
            let mut fluid_count = 0_u16;
            let mut last: Option<(BlockState, u8, bool, bool, bool, bool, i32)> = None;

            for (cell_idx, &state) in data.iter().enumerate() {
                let (out_idx, is_nonair, is_fluid, is_motion, is_no_leaves, be_type) = match last {
                    Some((s, oi, na, fl, mo, nl, be)) if s == state => (oi, na, fl, mo, nl, be),
                    _ => {
                        let wire_id = map
                            .get(state)
                            .ok_or(CandidateChunkError::UnmappedState(state))?
                            .value();
                        if !catalogue.ids().contains(&wire_id) {
                            return Err(CandidateChunkError::Section(
                                SectionError::UnsupportedBlock,
                            ));
                        }
                        let wi = match wire_palette[..wire_len]
                            .iter()
                            .position(|&id| id == wire_id)
                        {
                            Some(idx) => idx,
                            None => {
                                if wire_len >= wire_palette.len() {
                                    return Err(CandidateChunkError::Section(
                                        SectionError::PaletteLimit,
                                    ));
                                }
                                let idx = wire_len;
                                wire_palette[idx] = wire_id;
                                wire_len += 1;
                                idx
                            }
                        };
                        let oi = wi as u8;
                        let na = wire_id != air_id;
                        let fl = catalogue.is_fluid(wire_id);
                        let mo = na && limits.ground_cover_id != Some(wire_id);
                        let nl = mo && limits.leaves_id != Some(wire_id);
                        let be = if collect_be {
                            lookup_block_entity_type(wire_id, limits.block_entity_types)
                                .unwrap_or(-1)
                        } else {
                            -1
                        };
                        last = Some((state, oi, na, fl, mo, nl, be));
                        (oi, na, fl, mo, nl, be)
                    }
                };
                if is_fluid {
                    fluid_count += 1;
                }
                if is_nonair {
                    nonair += 1;
                    let height = (section * 16 + (cell_idx >> 8) + 1) as u16;
                    let column = cell_idx & 255;
                    heights[0][column] = heights[0][column].max(height);
                    if is_motion {
                        heights[1][column] = heights[1][column].max(height);
                        if is_no_leaves {
                            heights[2][column] = heights[2][column].max(height);
                        }
                    }
                }
                if be_type >= 0 && block_entities.len() < MAX_CHUNK_BLOCK_ENTITIES {
                    let packed_xz = (((cell_idx & 15) as u8) << 4) | (((cell_idx >> 4) & 15) as u8);
                    let y = (section as i16) * 16 + ((cell_idx >> 8) as i16) - 64;
                    block_entities.push((packed_xz, y, be_type));
                }
                indices[cell_idx] = out_idx;
            }
            emit_wire_section(
                nonair,
                fluid_count,
                &wire_palette[..wire_len],
                &indices,
                biomes,
                sections,
                cached_biomes,
            )
        }
    }
}

fn encode_wire_blocks_direct(
    blocks: &[i32; 4096],
    biomes: &[i32; 64],
    catalogue: &FiniteBlockCatalogue,
    sections: &mut Vec<u8>,
    cached_biomes: &mut Option<([i32; 64], Vec<u8>)>,
) -> Result<(), CandidateChunkError> {
    let air_id = catalogue.air();
    let mut wire_palette = [0_i32; MAX_SECTION_WIRE_PALETTE];
    let mut wire_len = 0_usize;
    let mut indices = [0_u8; 4096];
    let mut nonair = 0_u16;
    let mut fluid_count = 0_u16;
    let mut last: Option<(i32, u8)> = None;

    for (cell_idx, &wire_id) in blocks.iter().enumerate() {
        let out_idx = match last {
            Some((id, oi)) if id == wire_id => oi,
            _ => {
                if !catalogue.ids().contains(&wire_id) {
                    return Err(CandidateChunkError::Section(SectionError::UnsupportedBlock));
                }
                let wi = match wire_palette[..wire_len]
                    .iter()
                    .position(|&id| id == wire_id)
                {
                    Some(idx) => idx,
                    None => {
                        if wire_len >= wire_palette.len() {
                            return Err(CandidateChunkError::Section(SectionError::PaletteLimit));
                        }
                        let idx = wire_len;
                        wire_palette[idx] = wire_id;
                        wire_len += 1;
                        idx
                    }
                };
                let oi = wi as u8;
                last = Some((wire_id, oi));
                oi
            }
        };
        if wire_id != air_id {
            nonair += 1;
        }
        if catalogue.is_fluid(wire_id) {
            fluid_count += 1;
        }
        indices[cell_idx] = out_idx;
    }
    emit_wire_section(
        nonair,
        fluid_count,
        &wire_palette[..wire_len],
        &indices,
        biomes,
        sections,
        cached_biomes,
    )
}

#[inline]
fn bits_for_wire_palette(len: usize) -> u8 {
    if len <= 16 {
        4
    } else if len <= 32 {
        5
    } else if len <= 64 {
        6
    } else if len <= 128 {
        7
    } else {
        8
    }
}

fn emit_block_palette(
    nonair: u16,
    fluid_count: u16,
    wire_palette: &[i32],
    indices: &[u8; 4096],
    sections: &mut Vec<u8>,
) {
    sections.extend_from_slice(&(nonair as i16).to_be_bytes());
    sections.extend_from_slice(&(fluid_count as i16).to_be_bytes());
    if wire_palette.len() == 1 {
        sections.push(0);
        append_varint(sections, wire_palette[0]);
    } else {
        let bits = bits_for_wire_palette(wire_palette.len());
        sections.push(bits);
        append_varint(sections, wire_palette.len() as i32);
        for &id in wire_palette {
            append_varint(sections, id);
        }
        if bits == 4 {
            sections.reserve(2048);
            for row in indices.as_chunks::<16>().0 {
                let bytes: [u8; 8] = std::array::from_fn(|i| {
                    let lane = 14 - 2 * i;
                    row[lane] | (row[lane + 1] << 4)
                });
                sections.extend_from_slice(&bytes);
            }
            return;
        }
        let bits_usize = usize::from(bits);
        let lanes = 64 / bits_usize;
        for chunk in indices.chunks(lanes) {
            let mut word = 0_u64;
            for (lane, &index) in chunk.iter().enumerate() {
                word |= u64::from(index) << (lane * bits_usize);
            }
            sections.extend_from_slice(&word.to_be_bytes());
        }
    }
}

fn emit_wire_section(
    nonair: u16,
    fluid_count: u16,
    wire_palette: &[i32],
    indices: &[u8; 4096],
    biomes: &[i32; 64],
    sections: &mut Vec<u8>,
    cached_biomes: &mut Option<([i32; 64], Vec<u8>)>,
) -> Result<(), CandidateChunkError> {
    let start = sections.len();
    emit_block_palette(nonair, fluid_count, wire_palette, indices, sections);
    encode_biomes_into(biomes, sections, cached_biomes)?;
    if sections.len() - start > MAX_FINITE_SECTION_BYTES_CAPACITY {
        return Err(CandidateChunkError::OutputLimit);
    }
    Ok(())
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
    block_entities: &[(u8, i16, i32)],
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
    let be_bytes: usize = varint_length(block_entities.len())
        + block_entities
            .iter()
            .map(|&(_, _, type_id)| 1 + 2 + varint_length(type_id as usize) + 1)
            .sum::<usize>();
    let bytes = 8
        + heightmaps.len()
        + varint_length(sections.len())
        + sections.len()
        + be_bytes
        + light.len();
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
    append_length(&mut payload, block_entities.len());
    for &(packed_xz, y, type_id) in block_entities {
        payload.push(packed_xz);
        payload.extend_from_slice(&y.to_be_bytes());
        append_varint(&mut payload, type_id);
        payload.push(0); // TAG_End (absent update compound)
    }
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

/// Canonical O(1) optical light properties for any MC 26.3 `VanillaBlockState(0..=35722)`.
pub fn vanilla_block_light_props(state: BlockState) -> BlockLightProps {
    let vs = VanillaBlockState(state.0);
    BlockLightProps {
        opacity: opacity(vs),
        emission: luminance(vs),
    }
}

/// Maps any canonical MC 26.3 `VanillaBlockState` to its `BlockEntityTypeId` (`0..=48`),
/// if the block owns a block entity.
pub fn vanilla_block_entity_type(state: VanillaBlockState) -> Option<BlockEntityTypeId> {
    let block_id = state_to_block(state)?;
    let name = block_meta(block_id)?.name;
    vanilla_block_entity_type_for_name(name)
}

fn vanilla_block_entity_type_for_name(name: &str) -> Option<BlockEntityTypeId> {
    let id = match name {
        "furnace" => 0,
        "chest"
        | "copper_chest"
        | "exposed_copper_chest"
        | "weathered_copper_chest"
        | "oxidized_copper_chest"
        | "waxed_copper_chest"
        | "waxed_exposed_copper_chest"
        | "waxed_weathered_copper_chest"
        | "waxed_oxidized_copper_chest" => 1,
        "trapped_chest" => 2,
        "ender_chest" => 3,
        "jukebox" => 4,
        "dispenser" => 5,
        "dropper" => 6,
        _ if (name.ends_with("_sign") || name.ends_with("_wall_sign"))
            && !name.ends_with("_hanging_sign") =>
        {
            7
        }
        _ if name.ends_with("_hanging_sign") => 8,
        "spawner" => 9,
        "creaking_heart" => 10,
        "moving_piston" => 11,
        "brewing_stand" => 12,
        "enchanting_table" => 13,
        "end_portal" => 14,
        "beacon" => 15,
        _ if name != "piston_head" && (name.ends_with("_head") || name.ends_with("_skull")) => 16,
        "daylight_detector" => 17,
        "hopper" => 18,
        "comparator" => 19,
        _ if name.ends_with("_banner") => 20,
        "structure_block" => 21,
        "end_gateway" => 22,
        "command_block" | "repeating_command_block" | "chain_command_block" => 23,
        "shulker_box" => 24,
        _ if name.ends_with("_shulker_box") => 24,
        "conduit" => 25,
        "barrel" => 26,
        "smoker" => 27,
        "blast_furnace" => 28,
        "lectern" => 29,
        "bell" => 30,
        "jigsaw" => 31,
        "campfire" | "soul_campfire" => 32,
        "beehive" | "bee_nest" => 33,
        "sculk_sensor" => 34,
        "calibrated_sculk_sensor" => 35,
        "sculk_catalyst" => 36,
        "sculk_shrieker" => 37,
        "chiseled_bookshelf" => 38,
        _ if name.ends_with("_shelf") && name != "bookshelf" => 39,
        "suspicious_sand" | "suspicious_gravel" => 40,
        "decorated_pot" => 41,
        "crafter" => 42,
        "trial_spawner" => 43,
        "vault" => 44,
        "test_block" => 45,
        "test_instance_block" => 46,
        "copper_golem_statue" => 47,
        _ if name.ends_with("_copper_golem_statue") => 47,
        "potent_sulfur" => 48,
        _ => return None,
    };
    Some(BlockEntityTypeId(id))
}

#[inline]
fn is_vanilla_leaves(state: VanillaBlockState) -> bool {
    state_to_block(state)
        .and_then(block_meta)
        .is_some_and(|m| m.name.ends_with("_leaves"))
}

fn push_nbt_str_bytes(out: &mut Vec<u8>, s: &str) {
    let bytes = s.as_bytes();
    let len = bytes.len().min(u16::MAX as usize) as u16;
    out.extend_from_slice(&len.to_be_bytes());
    out.extend_from_slice(&bytes[..usize::from(len)]);
}

fn nbt_byte(out: &mut Vec<u8>, name: &str, value: i8) {
    out.push(1);
    push_nbt_str_bytes(out, name);
    out.push(value as u8);
}

fn nbt_short(out: &mut Vec<u8>, name: &str, value: i16) {
    out.push(2);
    push_nbt_str_bytes(out, name);
    out.extend_from_slice(&value.to_be_bytes());
}

fn nbt_int(out: &mut Vec<u8>, name: &str, value: i32) {
    out.push(3);
    push_nbt_str_bytes(out, name);
    out.extend_from_slice(&value.to_be_bytes());
}

fn nbt_long(out: &mut Vec<u8>, name: &str, value: i64) {
    out.push(4);
    push_nbt_str_bytes(out, name);
    out.extend_from_slice(&value.to_be_bytes());
}

fn nbt_string(out: &mut Vec<u8>, name: &str, value: &str) {
    out.push(8);
    push_nbt_str_bytes(out, name);
    push_nbt_str_bytes(out, value);
}

fn nbt_empty_list(out: &mut Vec<u8>, name: &str) {
    out.push(9);
    push_nbt_str_bytes(out, name);
    out.push(0); // TAG_End element type for empty list
    out.extend_from_slice(&0_i32.to_be_bytes());
}

fn nbt_sign_text(out: &mut Vec<u8>, name: &str) {
    out.push(10); // TAG_Compound
    push_nbt_str_bytes(out, name);
    nbt_string(out, "color", "black");
    nbt_byte(out, "has_glowing_text", 0);
    out.push(9); // TAG_List of TAG_String (4 empty lines)
    push_nbt_str_bytes(out, "messages");
    out.push(8);
    out.extend_from_slice(&4_i32.to_be_bytes());
    for _ in 0..4 {
        push_nbt_str_bytes(out, "");
    }
    out.push(0); // TAG_End
}

pub(crate) fn is_valid_unnamed_compound(bytes: &[u8]) -> bool {
    if bytes.first().copied() != Some(0x0a) {
        return false;
    }
    let limits = NbtLimits {
        maximum_bytes: 65_536,
        maximum_depth: 16,
        maximum_tags: 4096,
        maximum_collection_length: 1024,
        maximum_string_bytes: 4096,
    };
    parse_exact(bytes, RootMode::UnnamedNetwork, limits).is_ok_and(|root| root.tag_id == 0x0a)
}

/// Builds a valid MC 26.3 network `TAG_Compound` (`RootMode::UnnamedNetwork`, `0x0a ... 0x00`)
/// for any of the 49 `BlockEntityTypeId`s. Never emits a bare `TAG_End` (`0x00`) stub.
pub fn build_vanilla_block_entity_nbt(
    pos: BlockPos,
    be_type: BlockEntityTypeId,
    record: Option<&BlockEntityRecord>,
) -> Vec<u8> {
    if let Some(rec) = record
        && is_valid_unnamed_compound(&rec.nbt_payload)
    {
        if matches!(be_type.0, 0 | 27 | 28)
            && let Ok(updated) = ironleaf_storage::anvil::furnace::network(&rec.nbt_payload, None)
        {
            return updated;
        }
        return rec.nbt_payload.clone();
    }
    let type_name = block_entity_type_name(be_type).unwrap_or("chest");
    let full_id = format!("minecraft:{type_name}");
    let mut out = Vec::with_capacity(96);
    out.push(0x0a); // TAG_Compound (unnamed network root)
    nbt_string(&mut out, "id", &full_id);
    nbt_int(&mut out, "x", pos.x);
    nbt_int(&mut out, "y", pos.y);
    nbt_int(&mut out, "z", pos.z);
    nbt_byte(&mut out, "keepPacked", 0);

    match be_type.0 {
        0 | 27 | 28 => {
            // furnace, smoker, blast_furnace
            ironleaf_storage::region_checkpoint::append_furnace_fields(&mut out, 0, 0);
            nbt_empty_list(&mut out, "Items");
        }
        1 | 2 | 5 | 6 | 24 | 26 => {
            // chest, trapped_chest, dispenser, dropper, shulker_box, barrel
            nbt_empty_list(&mut out, "Items");
        }
        4 => {
            // jukebox
            nbt_long(&mut out, "ticks_since_song_started", 0);
        }
        7 | 8 => {
            // sign, hanging_sign
            nbt_byte(&mut out, "is_waxed", 0);
            nbt_sign_text(&mut out, "front_text");
            nbt_sign_text(&mut out, "back_text");
        }
        9 => {
            // mob_spawner
            nbt_short(&mut out, "Delay", 20);
            nbt_short(&mut out, "MinSpawnDelay", 200);
            nbt_short(&mut out, "MaxSpawnDelay", 800);
            nbt_short(&mut out, "SpawnCount", 4);
            nbt_short(&mut out, "MaxNearbyEntities", 6);
            nbt_short(&mut out, "RequiredPlayerRange", 16);
            nbt_short(&mut out, "SpawnRange", 4);
        }
        12 => {
            // brewing_stand
            nbt_short(&mut out, "BrewTime", 0);
            nbt_byte(&mut out, "Fuel", 0);
            nbt_empty_list(&mut out, "Items");
        }
        15 => {
            // beacon
            nbt_int(&mut out, "Levels", 0);
        }
        18 => {
            // hopper
            nbt_int(&mut out, "TransferCooldown", 0);
            nbt_empty_list(&mut out, "Items");
        }
        19 => {
            // comparator
            nbt_int(&mut out, "OutputSignal", 0);
        }
        20 => {
            // banner
            nbt_empty_list(&mut out, "patterns");
        }
        22 => {
            // end_gateway
            nbt_long(&mut out, "Age", 0);
            nbt_byte(&mut out, "ExactTeleport", 0);
        }
        29 => {
            // lectern
            nbt_int(&mut out, "Page", 0);
        }
        32 => {
            // campfire
            nbt_empty_list(&mut out, "Items");
        }
        33 => {
            // beehive
            nbt_empty_list(&mut out, "bees");
        }
        38 => {
            // chiseled_bookshelf
            nbt_empty_list(&mut out, "Items");
            nbt_int(&mut out, "last_interacted_slot", -1);
        }
        41 => {
            // decorated_pot
            nbt_empty_list(&mut out, "sherds");
        }
        42 => {
            // crafter
            nbt_int(&mut out, "crafting_ticks_remaining", 0);
            nbt_int(&mut out, "triggered", 0);
            nbt_empty_list(&mut out, "Items");
        }
        43 => {
            // trial_spawner
            nbt_long(&mut out, "cooldown_ends_at", 0);
            nbt_long(&mut out, "next_mob_spawns_at", 0);
        }
        44 => {
            // vault
            nbt_string(&mut out, "state", "inactive");
        }
        _ => {}
    }

    out.push(0x00); // TAG_End
    out
}

/// Output of `encode_vanilla_chunk_sections`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VanillaEncodedSections {
    pub sections_bytes: Vec<u8>,
    pub heights: [[u16; 256]; 3],
    pub detected_block_entities: Vec<(BlockPos, BlockEntityTypeId)>,
}

#[derive(Clone, Copy)]
struct VanillaCellMeta {
    wire_id: i32,
    is_nonair: bool,
    is_fluid: bool,
    is_motion: bool,
    is_no_leaves: bool,
    be_type: Option<BlockEntityTypeId>,
}

fn classify_vanilla_cell(state: BlockState) -> Result<VanillaCellMeta, CandidateChunkError> {
    let vs = VanillaBlockState(state.0);
    if !vs.is_valid() {
        return Err(CandidateChunkError::UnmappedState(state));
    }
    let wire_id = vs.0 as i32;
    let air = is_air(vs);
    let fluid = blocks::fluid_at(vs).is_some();
    let motion = blocks::blocks_motion(vs) || fluid;
    let no_leaves = motion && !is_vanilla_leaves(vs);
    let be_type = if air {
        None
    } else {
        vanilla_block_entity_type(vs)
    };
    Ok(VanillaCellMeta {
        wire_id,
        is_nonair: !air,
        is_fluid: fluid,
        is_motion: motion,
        is_no_leaves: no_leaves,
        be_type,
    })
}

// Each four-bit word holds one complete row. When every nonair state
// contributes to all three maps, classify pairs once, keep them packed
// and update all three heights from the same 16-bit occupancy mask.
// The first mention of each ID still determines its wire palette index.
fn encode_terrain_rows(
    palette: &[VanillaCellMeta],
    words: &[u64],
    section: usize,
    heights: &mut [[u16; 256]; 3],
    output: &mut Vec<u8>,
) -> Result<(), CandidateChunkError> {
    #[derive(Clone, Copy)]
    struct Pair {
        wire: u8,
        occupied: u16,
        fluids: u16,
    }

    let mut pairs = [None; 256];
    let mut ids = [0; 16];
    let mut used = 0;
    let mut indices = [u8::MAX; 16];
    let mut map = |index: usize| -> Result<(u8, VanillaCellMeta), CandidateChunkError> {
        let &meta = palette
            .get(index)
            .ok_or(CandidateChunkError::Section(SectionError::PaletteIndex))?;
        if indices[index] == u8::MAX {
            let id = meta.wire_id;
            let slot = ids[..used].iter().position(|&v| v == id).unwrap_or(used);
            if slot == used {
                ids[used] = id;
                used += 1;
            }
            indices[index] = slot as u8;
        }
        Ok((indices[index], meta))
    };
    let mut rows = [[0_u8; 8]; 256];
    let mut nonair = 0_u16;
    let mut fluid = 0_u16;
    for (row, (dest, &word)) in rows.iter_mut().zip(words).enumerate() {
        let mut mask = 0_u16;
        for (i, byte) in word.to_le_bytes().into_iter().enumerate() {
            let slot = &mut pairs[usize::from(byte)];
            let pair = match *slot {
                Some(value) => value,
                None => {
                    let (a, lo) = map(usize::from(byte & 15))?;
                    let (b, hi) = map(usize::from(byte >> 4))?;
                    *slot.insert(Pair {
                        wire: a | (b << 4),
                        occupied: u16::from(lo.is_nonair) | (u16::from(hi.is_nonair) << 1),
                        fluids: u16::from(lo.is_fluid) + u16::from(hi.is_fluid),
                    })
                }
            };
            mask |= pair.occupied << (2 * i);
            fluid += pair.fluids;
            dest[7 - i] = pair.wire;
        }
        nonair += mask.count_ones() as u16;
        let height = (section * 16 + (row >> 4) + 1) as u16;
        let base = (row & 15) << 4;
        if mask == u16::MAX {
            for map in &mut *heights {
                map[base..base + 16].fill(height);
            }
        } else {
            while mask != 0 {
                let i = base + mask.trailing_zeros() as usize;
                mask &= mask - 1;
                for map in &mut *heights {
                    map[i] = height;
                }
            }
        }
    }

    output.extend_from_slice(&nonair.to_be_bytes());
    output.extend_from_slice(&fluid.to_be_bytes());
    if used == 1 {
        output.push(0);
        append_varint(output, ids[0]);
    } else {
        output.push(4);
        append_varint(output, used as i32);
        for &id in &ids[..used] {
            append_varint(output, id);
        }
        output.extend_from_slice(rows.as_flattened());
    }
    Ok(())
}

/// Encodes all sections (`24` Overworld `-64..320`, `16` Nether/End `0..256`) using
/// unrestricted MC 26.3 `encode_vanilla_section` (0-bit SingleValue, 4..=8-bit Indirect,
/// 16-bit Direct blocks for >256 states, and 7-bit Direct biomes for 0..=66).
pub fn encode_vanilla_chunk_sections(
    chunk: ChunkPos,
    sections: &[ChunkSectionView<'_>],
    biome_sections: &[[i32; 64]],
    geometry: DimensionGeometry,
) -> Result<VanillaEncodedSections, CandidateChunkError> {
    if sections.len() != geometry.section_count || biome_sections.len() != geometry.section_count {
        return Err(CandidateChunkError::InvalidLimits);
    }
    for axis in [chunk.x, chunk.z] {
        axis.checked_mul(16)
            .and_then(|base| base.checked_add(15))
            .ok_or(CandidateChunkError::CoordinateOverflow)?;
    }

    let mut heights = [[0_u16; 256]; 3];
    let mut detected_block_entities = Vec::new();
    let mut sections_bytes = Vec::new();
    let mut cached_biomes: Option<([i32; 64], Vec<u8>)> = None;
    let mut append_biomes = |biomes: &[i32; 64], dst: &mut Vec<u8>| {
        if let Some((prior, bytes)) = &cached_biomes
            && prior == biomes
        {
            dst.extend_from_slice(bytes);
        } else {
            let bytes = encode_vanilla_biomes(biomes).map_err(CandidateChunkError::Section)?;
            dst.extend_from_slice(&bytes);
            cached_biomes = Some((*biomes, bytes));
        }
        Ok::<(), CandidateChunkError>(())
    };

    for (sec_idx, (&view, biomes)) in sections.iter().zip(biome_sections.iter()).enumerate() {
        let base_y = geometry.min_y + (sec_idx as i32) * 16;
        match view {
            ChunkSectionView::SingleValue(state) => {
                let meta = classify_vanilla_cell(state)?;
                if meta.is_nonair {
                    let height = ((sec_idx + 1) * 16) as u16;
                    for slot in &mut heights[0] {
                        *slot = (*slot).max(height);
                    }
                    if meta.is_motion {
                        for slot in &mut heights[1] {
                            *slot = (*slot).max(height);
                        }
                        if meta.is_no_leaves {
                            for slot in &mut heights[2] {
                                *slot = (*slot).max(height);
                            }
                        }
                    }
                }
                if let Some(be_type) = meta.be_type {
                    for ly in 0..16_i32 {
                        for lz in 0..16_i32 {
                            for lx in 0..16_i32 {
                                if detected_block_entities.len() >= MAX_VANILLA_CHUNK_BLOCK_ENTITIES
                                {
                                    break;
                                }
                                detected_block_entities.push((
                                    BlockPos {
                                        x: chunk.x * 16 + lx,
                                        y: base_y + ly,
                                        z: chunk.z * 16 + lz,
                                    },
                                    be_type,
                                ));
                            }
                        }
                    }
                }
                let nonair = if meta.is_nonair { 4096_u16 } else { 0 };
                let fluid = if meta.is_fluid { 4096_u16 } else { 0 };
                sections_bytes.extend_from_slice(&nonair.to_be_bytes());
                sections_bytes.extend_from_slice(&fluid.to_be_bytes());
                sections_bytes.push(0);
                append_varint(&mut sections_bytes, meta.wire_id);
                append_biomes(biomes, &mut sections_bytes)?;
            }
            ChunkSectionView::Indirect {
                palette,
                bits_per_entry,
                data,
                ..
            } => {
                if palette.len() > 256 || bits_per_entry == 0 || bits_per_entry > 8 {
                    return Err(CandidateChunkError::Section(SectionError::UnsupportedBits));
                }
                let mut pal_meta = [VanillaCellMeta {
                    wire_id: 0,
                    is_nonair: false,
                    is_fluid: false,
                    is_motion: false,
                    is_no_leaves: false,
                    be_type: None,
                }; 256];
                for (i, &state) in palette.iter().enumerate() {
                    pal_meta[i] = classify_vanilla_cell(state)?;
                }
                let meta = &pal_meta[..palette.len()];
                if bits_per_entry == 4
                    && palette.len() <= 16
                    && data.len() >= 256
                    && meta.iter().all(|m| {
                        m.be_type.is_none() && (!m.is_nonair || (m.is_motion && m.is_no_leaves))
                    })
                {
                    encode_terrain_rows(meta, data, sec_idx, &mut heights, &mut sections_bytes)?;
                    append_biomes(biomes, &mut sections_bytes)?;
                    continue;
                }
                let bits = usize::from(bits_per_entry);
                let lanes = 64 / bits;
                let mask = (1_u64 << bits) - 1;
                // Remap storage palette indices into first-occurrence
                // wire order during the existing metadata pass. Unused
                // entries disappear and duplicate wire IDs coalesce.
                let mut palette_map = [u16::MAX; 256];
                let mut ids = [0_i32; 256];
                let mut used = 0;
                let mut indices = [0_u8; 4096];
                let mut nonair = 0_u16;
                let mut fluid = 0_u16;
                let mut remap = |pi: usize| {
                    if palette_map[pi] == u16::MAX {
                        let id = pal_meta[pi].wire_id;
                        let slot = ids[..used].iter().position(|&v| v == id).unwrap_or(used);
                        if slot == used {
                            ids[used] = id;
                            used += 1;
                        }
                        palette_map[pi] = slot as u16;
                    }
                    palette_map[pi] as u8
                };
                let mut cell_idx = 0_usize;
                for &word in data {
                    if cell_idx >= 4096 {
                        break;
                    }
                    // A four-bit word spans one X row at a fixed Y
                    // and Z. Handle a uniform row with one palette lookup.
                    // Block entities must still be collected per position.
                    if bits == 4 && word == (word & 15) * 0x1111_1111_1111_1111 {
                        let pi = (word & 15) as usize;
                        if pi >= palette.len() {
                            return Err(CandidateChunkError::Section(SectionError::PaletteIndex));
                        }
                        let meta = pal_meta[pi];
                        if meta.be_type.is_none() {
                            indices[cell_idx..cell_idx + 16].fill(remap(pi));
                            fluid += 16 * u16::from(meta.is_fluid);
                            if meta.is_nonair {
                                nonair += 16;
                                let height = (sec_idx * 16 + (cell_idx >> 8) + 1) as u16;
                                let col = cell_idx & 255;
                                let n = 1
                                    + usize::from(meta.is_motion)
                                    + usize::from(meta.is_no_leaves);
                                for map in &mut heights[..n] {
                                    for h in &mut map[col..col + 16] {
                                        *h = (*h).max(height);
                                    }
                                }
                            }
                            cell_idx += 16;
                            continue;
                        }
                    }
                    let mut w = word;
                    let count = (4096 - cell_idx).min(lanes);
                    for _ in 0..count {
                        let pi = (w & mask) as usize;
                        w >>= bits;
                        if pi >= palette.len() {
                            return Err(CandidateChunkError::Section(SectionError::PaletteIndex));
                        }
                        let meta = pal_meta[pi];
                        indices[cell_idx] = remap(pi);
                        if meta.is_fluid {
                            fluid += 1;
                        }
                        if meta.is_nonair {
                            nonair += 1;
                            let height = (sec_idx * 16 + (cell_idx >> 8) + 1) as u16;
                            let col = cell_idx & 255;
                            heights[0][col] = heights[0][col].max(height);
                            if meta.is_motion {
                                heights[1][col] = heights[1][col].max(height);
                                if meta.is_no_leaves {
                                    heights[2][col] = heights[2][col].max(height);
                                }
                            }
                        }
                        if let Some(be_type) = meta.be_type
                            && detected_block_entities.len() < MAX_VANILLA_CHUNK_BLOCK_ENTITIES
                        {
                            let lx = (cell_idx & 15) as i32;
                            let lz = ((cell_idx >> 4) & 15) as i32;
                            let ly = (cell_idx >> 8) as i32;
                            detected_block_entities.push((
                                BlockPos {
                                    x: chunk.x * 16 + lx,
                                    y: base_y + ly,
                                    z: chunk.z * 16 + lz,
                                },
                                be_type,
                            ));
                        }
                        cell_idx += 1;
                    }
                }
                if cell_idx != 4096 {
                    return Err(CandidateChunkError::Section(SectionError::Count));
                }
                emit_block_palette(nonair, fluid, &ids[..used], &indices, &mut sections_bytes);
                append_biomes(biomes, &mut sections_bytes)?;
            }
            ChunkSectionView::Direct { data, .. } => {
                let mut blocks = [0_i32; 4096];
                let mut nonair = 0_u16;
                let mut fluid = 0_u16;
                let mut last: Option<(BlockState, VanillaCellMeta)> = None;
                for (cell_idx, &state) in data.iter().enumerate() {
                    let meta = match last {
                        Some((prev, prev_meta)) if prev == state => prev_meta,
                        _ => {
                            let m = classify_vanilla_cell(state)?;
                            last = Some((state, m));
                            m
                        }
                    };
                    blocks[cell_idx] = meta.wire_id;
                    if meta.is_fluid {
                        fluid += 1;
                    }
                    if meta.is_nonair {
                        nonair += 1;
                        let height = (sec_idx * 16 + (cell_idx >> 8) + 1) as u16;
                        let col = cell_idx & 255;
                        heights[0][col] = heights[0][col].max(height);
                        if meta.is_motion {
                            heights[1][col] = heights[1][col].max(height);
                            if meta.is_no_leaves {
                                heights[2][col] = heights[2][col].max(height);
                            }
                        }
                    }
                    if let Some(be_type) = meta.be_type
                        && detected_block_entities.len() < MAX_VANILLA_CHUNK_BLOCK_ENTITIES
                    {
                        let lx = (cell_idx & 15) as i32;
                        let lz = ((cell_idx >> 4) & 15) as i32;
                        let ly = (cell_idx >> 8) as i32;
                        detected_block_entities.push((
                            BlockPos {
                                x: chunk.x * 16 + lx,
                                y: base_y + ly,
                                z: chunk.z * 16 + lz,
                            },
                            be_type,
                        ));
                    }
                }
                let encoded = encode_vanilla_section(
                    SectionInput {
                        blocks: &blocks,
                        biomes,
                    },
                    nonair,
                    fluid,
                )
                .map_err(CandidateChunkError::Section)?;
                sections_bytes.extend_from_slice(&encoded);
            }
        }
    }

    Ok(VanillaEncodedSections {
        sections_bytes,
        heights,
        detected_block_entities,
    })
}

fn scan_container_len(
    input: &[u8],
    cells: usize,
    direct_bits: u8,
) -> Result<usize, CandidateChunkError> {
    let bits = *input
        .first()
        .ok_or(CandidateChunkError::Wire(WireError::Incomplete))?;
    let mut cur = 1_usize;
    if bits == 0 {
        let (_, len) = decode_varint(&input[cur..]).map_err(CandidateChunkError::Wire)?;
        cur += len;
        return Ok(cur);
    }
    if bits == direct_bits {
        let lanes = 64 / usize::from(direct_bits);
        let words = cells.div_ceil(lanes);
        cur += words * 8;
        if cur > input.len() {
            return Err(CandidateChunkError::Wire(WireError::Incomplete));
        }
        return Ok(cur);
    }
    let (pal_len, pal_var_len) = decode_varint(&input[cur..]).map_err(CandidateChunkError::Wire)?;
    if pal_len < 0 {
        return Err(CandidateChunkError::Section(SectionError::NegativeId));
    }
    cur += pal_var_len;
    for _ in 0..pal_len {
        let (_, id_len) = decode_varint(&input[cur..]).map_err(CandidateChunkError::Wire)?;
        cur += id_len;
    }
    let lanes = 64 / usize::from(bits);
    if lanes == 0 {
        return Err(CandidateChunkError::Section(SectionError::UnsupportedBits));
    }
    let words = cells.div_ceil(lanes);
    cur += words * 8;
    if cur > input.len() {
        return Err(CandidateChunkError::Wire(WireError::Incomplete));
    }
    Ok(cur)
}

/// Decodes `geometry.section_count` concatenated MC 26.3 `LevelChunkSection` records
/// using `decode_vanilla_section`.
pub fn decode_vanilla_chunk_sections(
    payload: &[u8],
    geometry: DimensionGeometry,
) -> Result<Vec<SectionData>, CandidateChunkError> {
    let mut out = Vec::new();
    out.try_reserve_exact(geometry.section_count)
        .map_err(|_| CandidateChunkError::AllocationCapacity)?;
    let mut cur = 0_usize;
    for _ in 0..geometry.section_count {
        if cur + 4 > payload.len() {
            return Err(CandidateChunkError::Wire(WireError::Incomplete));
        }
        let sec_start = cur;
        cur += 4;
        cur += scan_container_len(&payload[cur..], 4096, DIRECT_BLOCK_BITS)?;
        cur += scan_container_len(&payload[cur..], 64, DIRECT_BIOME_BITS)?;
        let decoded = decode_vanilla_section(&payload[sec_start..cur])
            .map_err(CandidateChunkError::Section)?;
        out.push(decoded);
    }
    if cur != payload.len() {
        return Err(CandidateChunkError::Section(SectionError::TrailingPayload));
    }
    Ok(out)
}

/// Encodes `ChunkLightData` parameterized by `DimensionGeometry` (`26` layers Overworld,
/// `18` layers Nether/End).
pub fn encode_chunk_light_bytes_with_geometry(
    light: &ChunkLightData,
    geometry: DimensionGeometry,
    maximum_bytes: usize,
) -> Result<Vec<u8>, CandidateChunkError> {
    let chunk_geo = ChunkGeometry::new(geometry.min_y, geometry.height)
        .map_err(CandidateChunkError::Semantic)?;
    encode_light(
        LightInput {
            masks: light.masks(),
            sky: light.sky_arrays(),
            block: light.block_arrays(),
        },
        chunk_geo,
        SemanticLimits {
            maximum_bytes: maximum_bytes.min(MAXIMUM_SEMANTIC_BYTES),
        },
    )
    .map_err(CandidateChunkError::Semantic)
}

fn collect_merged_vanilla_block_entities(
    detected: &[(BlockPos, BlockEntityTypeId)],
    explicit: &[&BlockEntityRecord],
) -> Vec<(u8, i16, i32, Vec<u8>)> {
    use std::collections::BTreeMap;

    let mut explicit_map: BTreeMap<BlockPos, &BlockEntityRecord> = BTreeMap::new();
    for &rec in explicit {
        explicit_map.insert(rec.pos, rec);
    }
    let mut merged: BTreeMap<BlockPos, (BlockEntityTypeId, Option<&BlockEntityRecord>)> =
        BTreeMap::new();
    for &(pos, be_type) in detected {
        let rec = explicit_map.remove(&pos);
        merged.insert(pos, (be_type, rec));
    }
    for (pos, rec) in explicit_map {
        if merged.len() >= MAX_VANILLA_CHUNK_BLOCK_ENTITIES {
            break;
        }
        merged.insert(pos, (rec.be_type, Some(rec)));
    }
    let mut out = Vec::with_capacity(merged.len().min(MAX_VANILLA_CHUNK_BLOCK_ENTITIES));
    for (pos, (be_type, rec)) in merged.into_iter().take(MAX_VANILLA_CHUNK_BLOCK_ENTITIES) {
        let packed_xz = (((pos.x.rem_euclid(16)) as u8) << 4) | ((pos.z.rem_euclid(16)) as u8);
        let y = pos.y as i16;
        let nbt = build_vanilla_block_entity_nbt(pos, be_type, rec);
        out.push((packed_xz, y, i32::from(be_type.0), nbt));
    }
    out
}

fn assemble_vanilla_chunk_payload(
    chunk: ChunkPos,
    geometry: DimensionGeometry,
    maximum_output_bytes: usize,
    sections: &[u8],
    heights: &[[u16; 256]; 3],
    block_entities: &[(u8, i16, i32, Vec<u8>)],
    light: &[u8],
) -> Result<Vec<u8>, CandidateChunkError> {
    if maximum_output_bytes > MAXIMUM_VANILLA_CHUNK_BYTES {
        return Err(CandidateChunkError::InvalidLimits);
    }
    let chunk_geo = ChunkGeometry::new(geometry.min_y, geometry.height)
        .map_err(CandidateChunkError::Semantic)?;
    let semantic_limits = SemanticLimits {
        maximum_bytes: MAXIMUM_SEMANTIC_BYTES,
    };
    let [surface, motion, motion_without_leaves] = heights;
    let maps = [(1, surface), (4, motion), (5, motion_without_leaves)]
        .map(|(kind, columns)| pack_heightmap(kind, columns, chunk_geo));
    let [a, b, c] = maps;
    let heightmaps = encode_heightmaps(
        &[
            a.map_err(CandidateChunkError::Semantic)?,
            b.map_err(CandidateChunkError::Semantic)?,
            c.map_err(CandidateChunkError::Semantic)?,
        ],
        chunk_geo,
        semantic_limits,
    )
    .map_err(CandidateChunkError::Semantic)?;

    let be_bytes: usize = varint_length(block_entities.len())
        + block_entities
            .iter()
            .map(|(_, _, type_id, nbt)| 1 + 2 + varint_length(*type_id as usize) + nbt.len())
            .sum::<usize>();
    let bytes = 8
        + heightmaps.len()
        + varint_length(sections.len())
        + sections.len()
        + be_bytes
        + light.len();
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
    append_length(&mut payload, block_entities.len());
    for (packed_xz, y, type_id, nbt) in block_entities {
        payload.push(*packed_xz);
        payload.extend_from_slice(&y.to_be_bytes());
        append_varint(&mut payload, *type_id);
        payload.extend_from_slice(nbt);
    }
    payload.extend_from_slice(light);
    Ok(payload)
}

fn vanilla_chunk_context_key(
    geometry: DimensionGeometry,
    biome_sections: &[[i32; 64]],
    block_entities: &[&BlockEntityRecord],
) -> u128 {
    let mut hash = VANILLA_REAL_LIGHT_CONTEXT_TAG;
    let mix = |h: &mut u128, bytes: &[u8]| {
        for &b in bytes {
            *h ^= u128::from(b);
            *h = h.wrapping_mul(0x0000_0000_0100_0000_0000_0000_0000_013b);
        }
    };
    mix(&mut hash, &geometry.min_y.to_le_bytes());
    mix(&mut hash, &geometry.height.to_le_bytes());
    for section in biome_sections {
        for &b in section {
            mix(&mut hash, &b.to_le_bytes());
        }
    }
    mix(&mut hash, &(block_entities.len() as u64).to_le_bytes());
    for rec in block_entities {
        mix(&mut hash, &rec.pos.x.to_le_bytes());
        mix(&mut hash, &rec.pos.y.to_le_bytes());
        mix(&mut hash, &rec.pos.z.to_le_bytes());
        mix(&mut hash, &rec.be_type.0.to_le_bytes());
        mix(&mut hash, &(rec.nbt_payload.len() as u64).to_le_bytes());
    }
    hash
}

/// Renders an unrestricted MC 26.3 chunk payload (`0x2e` body) from a `ChunkEditor`,
/// using `ChunkLightData::compute_with_neighbors` when neighbor chunks are resident
/// (falling back to single-chunk light when no neighbors are present), 16-bit Direct
/// block sections when `>256` states appear, 7-bit Direct biomes, `DimensionGeometry`,
/// and full MC 26.3 NBT compound payloads for up to `4096` block entities.
pub fn render_vanilla_editor_chunk(
    editor: &ChunkEditor,
    position: ChunkPos,
    biome_sections: &[[i32; 64]],
    maximum_output_bytes: usize,
) -> Result<Arc<[u8]>, CandidateChunkError> {
    if maximum_output_bytes > MAXIMUM_VANILLA_CHUNK_BYTES {
        return Err(CandidateChunkError::InvalidLimits);
    }
    let geometry = editor.geometry();
    let explicit_bes = editor.chunk_block_entities(position);
    let context_key = vanilla_chunk_context_key(geometry, biome_sections, &explicit_bes);
    if let Some(cached) = editor.cached_wire_payload_for_context(position, context_key) {
        if cached.len() > maximum_output_bytes {
            return Err(CandidateChunkError::OutputLimit);
        }
        return Ok(cached);
    }
    let section_views = editor
        .chunk_section_views(position)
        .ok_or(CandidateChunkError::Source(
            SnapshotCaptureError::Unavailable,
        ))?;
    let encoded_sections =
        encode_vanilla_chunk_sections(position, &section_views, biome_sections, geometry)?;
    let light_data = editor
        .chunk_light_with_neighbors_with_shapes(position, vanilla_light_shape_props)
        .ok_or(CandidateChunkError::Source(
            SnapshotCaptureError::Unavailable,
        ))?;
    let light_bytes =
        encode_chunk_light_bytes_with_geometry(&light_data, geometry, maximum_output_bytes)?;
    let block_entities = collect_merged_vanilla_block_entities(
        &encoded_sections.detected_block_entities,
        &explicit_bes,
    );
    let payload = assemble_vanilla_chunk_payload(
        position,
        geometry,
        maximum_output_bytes,
        &encoded_sections.sections_bytes,
        &encoded_sections.heights,
        &block_entities,
        &light_bytes,
    )?;
    let arc_payload: Arc<[u8]> = Arc::from(payload);
    editor.cache_wire_payload_for_context(position, context_key, Arc::clone(&arc_payload));
    Ok(arc_payload)
}

/// Renders, cross-chunk lights, and zlib-compresses an unrestricted MC 26.3 `0x2e`
/// chunk frame (`[PacketLength][DataLength][body]`), caching by `(position, revision, threshold)`.
pub fn stage_vanilla_chunk_compressed(
    editor: &ChunkEditor,
    position: ChunkPos,
    biome_sections: &[[i32; 64]],
    maximum_output_bytes: usize,
    threshold: usize,
    frame_limits: FrameLimits,
) -> Result<Arc<[u8]>, CandidateChunkError> {
    if maximum_output_bytes > MAXIMUM_VANILLA_CHUNK_BYTES {
        return Err(CandidateChunkError::InvalidLimits);
    }
    let geometry = editor.geometry();
    let explicit_bes = editor.chunk_block_entities(position);
    let context_key = vanilla_chunk_context_key(geometry, biome_sections, &explicit_bes);
    if let Some(cached) = editor.cached_compressed_frame_for_context(
        position,
        threshold,
        context_key,
        maximum_output_bytes,
        frame_limits,
    ) {
        return Ok(cached);
    }
    let raw_payload =
        render_vanilla_editor_chunk(editor, position, biome_sections, maximum_output_bytes)?;
    let framed = encode_compressed(
        CHUNK_WITH_LIGHT_PACKET_ID,
        &raw_payload,
        threshold,
        frame_limits,
    )
    .map_err(CandidateChunkError::Wire)?;
    let arc_frame: Arc<[u8]> = Arc::from(framed);
    editor.cache_compressed_frame_for_context(
        position,
        threshold,
        context_key,
        raw_payload.len(),
        frame_limits,
        Arc::clone(&arc_frame),
    );
    Ok(arc_frame)
}

/// Renders and compresses an unrestricted MC 26.3 `0x2e` chunk frame directly from a
/// `ChunkSnapshot` and optional neighbor `ChunkSnapshot`s. Uses `ChunkLightData::compute_with_neighbors`
/// when `neighbors` is non-empty, falling back to single-chunk light when `neighbors` is empty.
#[allow(clippy::too_many_arguments)]
pub fn stage_vanilla_snapshot_chunk_compressed(
    center: &ChunkSnapshot,
    neighbors: &[&ChunkSnapshot],
    geometry: DimensionGeometry,
    biome_sections: &[[i32; 64]],
    block_entities: &[BlockEntityRecord],
    maximum_output_bytes: usize,
    threshold: usize,
    frame_limits: FrameLimits,
) -> Result<Vec<u8>, CandidateChunkError> {
    if maximum_output_bytes > MAXIMUM_VANILLA_CHUNK_BYTES {
        return Err(CandidateChunkError::InvalidLimits);
    }
    let mut store = ChunkStore::new_with_geometry(
        geometry,
        center.default_state,
        1 + neighbors.len(),
        crate::edit_owner::FULL_DEPTH_REGION_ENTRIES,
    );
    if store.restore_chunk(center).is_err() {
        return Err(CandidateChunkError::Mapping);
    }
    let mut has_neighbor = false;
    for &neighbor in neighbors {
        if neighbor.position != center.position
            && center.position.x.abs_diff(neighbor.position.x) <= 1
            && center.position.z.abs_diff(neighbor.position.z) <= 1
            && !store.is_loaded(neighbor.position)
        {
            if store.restore_chunk(neighbor).is_err() {
                return Err(CandidateChunkError::Mapping);
            }
            has_neighbor = true;
        }
    }
    let light_data = if has_neighbor {
        ChunkLightData::compute_with_neighbors_with_shapes(
            &store,
            center.position,
            vanilla_light_shape_props,
        )
    } else {
        ChunkLightData::compute_from_chunk_with_shapes(
            &store,
            center.position,
            vanilla_light_shape_props,
        )
    }
    .ok_or(CandidateChunkError::Source(
        SnapshotCaptureError::Unavailable,
    ))?;
    stage_loaded_chunk_compressed(
        &store,
        center.position,
        geometry,
        &light_data,
        biome_sections,
        block_entities,
        maximum_output_bytes,
        threshold,
        frame_limits,
    )
}

/// Use resident section views and the dimension's propagated light without
/// copying nine chunks, restoring a new store, or running another light pass.
#[allow(clippy::too_many_arguments)]
pub(crate) fn stage_loaded_chunk_compressed(
    store: &ChunkStore,
    position: ChunkPos,
    geometry: DimensionGeometry,
    light_data: &ChunkLightData,
    biome_sections: &[[i32; 64]],
    block_entities: &[BlockEntityRecord],
    maximum_output_bytes: usize,
    threshold: usize,
    frame_limits: FrameLimits,
) -> Result<Vec<u8>, CandidateChunkError> {
    if maximum_output_bytes > MAXIMUM_VANILLA_CHUNK_BYTES {
        return Err(CandidateChunkError::InvalidLimits);
    }
    let views = store
        .chunk_section_views(position)
        .ok_or(CandidateChunkError::Source(
            SnapshotCaptureError::Unavailable,
        ))?;
    let encoded_sections =
        encode_vanilla_chunk_sections(position, &views, biome_sections, geometry)?;
    let light_bytes =
        encode_chunk_light_bytes_with_geometry(light_data, geometry, maximum_output_bytes)?;
    let be_refs: Vec<&BlockEntityRecord> = block_entities
        .iter()
        .filter(|rec| chunk_position(rec.pos) == position && geometry.contains_y(rec.pos.y))
        .collect();
    let merged_bes =
        collect_merged_vanilla_block_entities(&encoded_sections.detected_block_entities, &be_refs);
    let raw_payload = assemble_vanilla_chunk_payload(
        position,
        geometry,
        maximum_output_bytes,
        &encoded_sections.sections_bytes,
        &encoded_sections.heights,
        &merged_bes,
        &light_bytes,
    )?;
    ironleaf_wire::frame::encode_chunk_compressed(
        CHUNK_WITH_LIGHT_PACKET_ID,
        &raw_payload,
        threshold,
        frame_limits,
    )
    .map_err(CandidateChunkError::Wire)
}

#[cfg(test)]
mod paletted_wire_tests {
    use super::*;
    use crate::edit_owner::FULL_DEPTH_REGION_ENTRIES;
    use crate::normal_region::{
        AIR, BEDROCK, DIRT, GRASS, OAK_LEAVES, OAK_LOG, OAK_PLANKS, SHORT_GRASS,
        SHORT_GRASS_WIRE_ID, STONE, SURFACE,
    };
    const TEST_OAK_LEAVES_WIRE_ID: i32 = 294;
    use crate::section_projection::{MapLimits, StateMapping};
    use ironleaf_java::section_wire::encode_section_with_catalogue;
    use ironleaf_model::BlockPos;
    use ironleaf_sim::BlockCommand;
    use ironleaf_world::{ChunkSnapshot, LocalBlockPos};

    fn show<E: core::fmt::Debug>(err: E) -> String {
        format!("{err:?}")
    }

    fn test_map_and_catalogue() -> Result<(StateRegistryMap, FiniteBlockCatalogue), String> {
        let states = [
            (AIR, 0),
            (SURFACE, 14),
            (STONE, 1),
            (GRASS, 9),
            (DIRT, 10),
            (BEDROCK, 85),
            (OAK_LOG, 137),
            (OAK_LEAVES, TEST_OAK_LEAVES_WIRE_ID),
            (OAK_PLANKS, 15),
            (SHORT_GRASS, SHORT_GRASS_WIRE_ID),
        ]
        .map(|(state, external_id)| StateMapping { state, external_id });
        let map = StateRegistryMap::new(
            &states,
            MapLimits {
                maximum_entries: states.len(),
            },
        )
        .map_err(show)?;
        let catalogue =
            FiniteBlockCatalogue::new(0, &states.map(|entry| entry.external_id)).map_err(show)?;
        Ok((map, catalogue))
    }

    #[test]
    fn direct_editor_projection_and_snapshot_match_reference_section_wire_bit_for_bit()
    -> Result<(), String> {
        let (map, catalogue) = test_map_and_catalogue()?;
        let pos = ChunkPos { x: 1, z: -2 };
        let mut entries = Vec::new();
        // Mix sparse, full-uniform stone section (-48..-32), and dense non-first-use section (64..80).
        for y in -48..-32 {
            for z in 0..16_u8 {
                for x in 0..16_u8 {
                    entries.push((LocalBlockPos { x, y, z }, STONE));
                }
            }
        }
        entries.push((LocalBlockPos { x: 0, y: -64, z: 0 }, BEDROCK));
        entries.push((LocalBlockPos { x: 2, y: 65, z: 3 }, DIRT));
        entries.push((LocalBlockPos { x: 2, y: 66, z: 3 }, GRASS));
        entries.push((LocalBlockPos { x: 2, y: 67, z: 3 }, SHORT_GRASS));
        entries.push((LocalBlockPos { x: 4, y: 68, z: 5 }, OAK_LOG));
        entries.push((LocalBlockPos { x: 4, y: 70, z: 5 }, OAK_LEAVES));
        entries.push((
            LocalBlockPos {
                x: 15,
                y: 319,
                z: 15,
            },
            OAK_PLANKS,
        ));
        entries.sort_by_key(|(p, _)| *p);

        let snap = ChunkSnapshot {
            position: pos,
            default_state: AIR,
            entries,
        };
        let mut editor =
            ChunkEditor::new_streaming_overworld(pos, 0, vec![snap.clone()]).map_err(show)?;
        // Set one block then clear it to exercise Indirect palette order differences vs YZX first-use.
        editor
            .apply(BlockCommand {
                position: BlockPos {
                    x: 16,
                    y: 64,
                    z: -32,
                },
                expected: AIR,
                replacement: OAK_PLANKS,
            })
            .map_err(show)?;

        let mut biome_sections = [[0_i32; 64]; 24];
        for (i, slot) in biome_sections[8].iter_mut().enumerate() {
            *slot = if i % 2 == 0 { 0 } else { 1 };
        }
        let limits = MappedChunkLimits {
            maximum_entries: FULL_DEPTH_REGION_ENTRIES,
            maximum_output_bytes: MAXIMUM_CHUNK_BYTES,
            ground_cover_id: Some(SHORT_GRASS_WIRE_ID),
            leaves_id: Some(TEST_OAK_LEAVES_WIRE_ID),
            block_entity_types: &[],
        };
        let mut credits_snap = ProjectionCredits {
            cells: CHUNK_CELLS * 2,
            comparisons: CHUNK_CELLS * map.len() * 2,
        };
        let mut credits_editor = credits_snap;

        let captured = editor
            .capture_projection_source(FULL_DEPTH_REGION_ENTRIES)
            .map_err(show)?;
        let expected_payload = render_mapped_snapshot_chunk(
            &captured,
            &map,
            &catalogue,
            &biome_sections,
            limits,
            &mut credits_snap,
        )
        .map_err(show)?;

        let actual_arc = render_mapped_editor_chunk(
            &editor,
            pos,
            &map,
            &catalogue,
            &biome_sections,
            MappedChunkLimits {
                maximum_entries: FULL_DEPTH_REGION_ENTRIES,
                maximum_output_bytes: MAXIMUM_CHUNK_BYTES,
                ground_cover_id: Some(SHORT_GRASS_WIRE_ID),
                leaves_id: Some(TEST_OAK_LEAVES_WIRE_ID),
                block_entity_types: &[],
            },
            &mut credits_editor,
        )
        .map_err(show)?;
        assert_eq!(actual_arc.as_ref(), expected_payload.as_slice());
        assert_eq!(credits_editor, credits_snap);

        // Cache hit must return the exact same Arc<[u8]> pointer.
        let cached_arc = render_mapped_editor_chunk(
            &editor,
            pos,
            &map,
            &catalogue,
            &biome_sections,
            MappedChunkLimits {
                maximum_entries: FULL_DEPTH_REGION_ENTRIES,
                maximum_output_bytes: MAXIMUM_CHUNK_BYTES,
                ground_cover_id: Some(SHORT_GRASS_WIRE_ID),
                leaves_id: Some(TEST_OAK_LEAVES_WIRE_ID),
                block_entity_types: &[],
            },
            &mut credits_editor,
        )
        .map_err(show)?;
        assert!(Arc::ptr_eq(&actual_arc, &cached_arc));
        assert!(editor.cached_wire_payload(pos).is_some());

        // Cross-check single encoded section bytes against encode_section_with_catalogue directly.
        let mut section_blocks = [0_i32; 4096];
        for (lpos, state) in &captured.entries {
            if (-64..320).contains(&lpos.y) && ((lpos.y + 64) / 16) == 8 {
                let ly = ((lpos.y + 64) % 16) as usize;
                let idx = ly * 256 + usize::from(lpos.z) * 16 + usize::from(lpos.x);
                section_blocks[idx] = map
                    .get(*state)
                    .ok_or_else(|| "unmapped".to_owned())?
                    .value();
            }
        }
        let ref_section = encode_section_with_catalogue(
            SectionInput {
                blocks: &section_blocks,
                biomes: &biome_sections[8],
            },
            &catalogue,
            SectionLimits {
                maximum_bytes: MAXIMUM_FINITE_SECTION_BYTES,
                maximum_cells: 4160,
                maximum_comparisons: catalogue.comparison_ceiling(),
            },
        )
        .map_err(show)?;
        let mut direct_out = Vec::new();
        let mut cached_empty = None;
        let mut cached_biomes = None;
        let mut heights = [[0_u16; 256]; 3];
        let mut block_entities = Vec::new();
        let view = editor
            .chunk_section(pos, 8)
            .ok_or_else(|| "missing section 8".to_owned())?;
        encode_section_view_direct(
            8,
            view,
            &biome_sections[8],
            &map,
            &catalogue,
            &MappedChunkLimits {
                maximum_entries: FULL_DEPTH_REGION_ENTRIES,
                maximum_output_bytes: MAXIMUM_CHUNK_BYTES,
                ground_cover_id: Some(SHORT_GRASS_WIRE_ID),
                leaves_id: Some(TEST_OAK_LEAVES_WIRE_ID),
                block_entity_types: &[],
            },
            &mut heights,
            &mut direct_out,
            &mut block_entities,
            &mut cached_empty,
            &mut cached_biomes,
        )
        .map_err(show)?;
        assert!(block_entities.is_empty());
        assert_eq!(direct_out, ref_section);
        Ok(())
    }

    #[test]
    fn direct_section_encoding_handles_direct_sections_and_cache_invalidation_on_edit_and_shift()
    -> Result<(), String> {
        let mut mappings = vec![StateMapping {
            state: AIR,
            external_id: 0,
        }];
        // Map 300 distinct BlockStates (aliased onto 2 wire IDs) to force a Direct section.
        for i in 1..=300_u32 {
            mappings.push(StateMapping {
                state: BlockState(i + 100),
                external_id: if i % 2 == 0 { 1 } else { 14 },
            });
        }
        let map = StateRegistryMap::new(
            &mappings,
            MapLimits {
                maximum_entries: mappings.len(),
            },
        )
        .map_err(show)?;
        let catalogue = FiniteBlockCatalogue::new(0, &[0, 1, 14]).map_err(show)?;

        let make_chunk = |position: ChunkPos| {
            let mut entries = Vec::new();
            for i in 1..=300_u32 {
                let x = ((i - 1) % 16) as u8;
                let z = (((i - 1) / 16) % 16) as u8;
                let y = ((i - 1) / 256) as i32;
                entries.push((LocalBlockPos { x, y, z }, BlockState(i + 100)));
            }
            entries.sort_by_key(|(p, _)| *p);
            ChunkSnapshot {
                position,
                default_state: AIR,
                entries,
            }
        };
        let window_snaps: Vec<_> = (-1..=1)
            .flat_map(|dx| (-1..=1).map(move |dz| make_chunk(ChunkPos { x: dx, z: dz })))
            .collect();
        let mut editor =
            ChunkEditor::new_streaming_overworld(ChunkPos { x: 0, z: 0 }, 1, window_snaps)
                .map_err(show)?;

        let origin = ChunkPos { x: 0, z: 0 };
        let retained = ChunkPos { x: 1, z: 0 };
        let leaving_chunk = ChunkPos { x: -1, z: 0 };
        assert!(matches!(
            editor.chunk_section(origin, 4),
            Some(ChunkSectionView::Direct {
                non_default: 300,
                ..
            })
        ));
        let biomes = [[0_i32; 64]; 24];
        let mut credits = ProjectionCredits {
            cells: CHUNK_CELLS * 10,
            comparisons: CHUNK_CELLS * map.len() * 10,
        };
        let limits = || MappedChunkLimits {
            maximum_entries: FULL_DEPTH_REGION_ENTRIES,
            maximum_output_bytes: MAXIMUM_CHUNK_BYTES,
            ground_cover_id: None,
            leaves_id: None,
            block_entity_types: &[],
        };

        let p0 = render_mapped_editor_chunk(
            &editor,
            origin,
            &map,
            &catalogue,
            &biomes,
            limits(),
            &mut credits,
        )
        .map_err(show)?;
        let snap_p0 = render_mapped_snapshot_chunk(
            &editor
                .capture_resident_projection_source(origin, FULL_DEPTH_REGION_ENTRIES)
                .map_err(show)?,
            &map,
            &catalogue,
            &biomes,
            limits(),
            &mut credits,
        )
        .map_err(show)?;
        assert_eq!(p0.as_ref(), snap_p0.as_slice());

        let _ = render_mapped_editor_chunk(
            &editor,
            retained,
            &map,
            &catalogue,
            &biomes,
            limits(),
            &mut credits,
        )
        .map_err(show)?;
        let _ = render_mapped_editor_chunk(
            &editor,
            leaving_chunk,
            &map,
            &catalogue,
            &biomes,
            limits(),
            &mut credits,
        )
        .map_err(show)?;

        // Shift window east by 1: leaving chunks are evicted, retained chunks stay cached.
        let leaving = vec![
            ChunkPos { x: -1, z: -1 },
            ChunkPos { x: -1, z: 0 },
            ChunkPos { x: -1, z: 1 },
        ];
        let entering = vec![
            make_chunk(ChunkPos { x: 2, z: -1 }),
            make_chunk(ChunkPos { x: 2, z: 0 }),
            make_chunk(ChunkPos { x: 2, z: 1 }),
        ];
        editor
            .shift_streaming_window(ChunkPos { x: 1, z: 0 }, &leaving, entering)
            .map_err(show)?;
        assert!(editor.cached_wire_payload(leaving_chunk).is_none());
        assert!(editor.cached_wire_payload(retained).is_some());

        // Editing a block invalidates cached payloads via revision bump.
        editor
            .apply(BlockCommand {
                position: BlockPos { x: 0, y: 5, z: 0 },
                expected: AIR,
                replacement: BlockState(101),
            })
            .map_err(show)?;
        assert!(editor.cached_wire_payload(origin).is_none());
        let p1 = render_mapped_editor_chunk(
            &editor,
            origin,
            &map,
            &catalogue,
            &biomes,
            limits(),
            &mut credits,
        )
        .map_err(show)?;
        assert_ne!(p0.as_ref(), p1.as_ref());
        Ok(())
    }

    #[test]
    fn real_bfs_light_encode_decode_roundtrip_and_compressed_editor_cache() -> Result<(), String> {
        use ironleaf_java::chunk_semantics::decode_light;
        use ironleaf_wire::frame::decode_compressed;
        use ironleaf_wire::primitive::decode_varint;
        use ironleaf_world::chunk_light::ALL_LIGHT_LAYERS_MASK;

        let (map, catalogue) = test_map_and_catalogue()?;
        let pos = ChunkPos { x: 0, z: 0 };
        let mut entries = Vec::new();
        // Stone terrain up to y = 60, buried cave at y = 10..=15 with a torch (OAK_PLANKS as emitter).
        for x in 0..16_u8 {
            for z in 0..16_u8 {
                for y in -64..=60 {
                    if (10..=15).contains(&y) && (4..=11).contains(&x) && (4..=11).contains(&z) {
                        continue;
                    }
                    entries.push((LocalBlockPos { x, y, z }, STONE));
                }
            }
        }
        entries.push((LocalBlockPos { x: 8, y: 11, z: 8 }, OAK_PLANKS));
        entries.push((LocalBlockPos { x: 2, y: 70, z: 2 }, OAK_LEAVES));
        entries.sort_by_key(|(p, _)| *p);

        let snap = ChunkSnapshot {
            position: pos,
            default_state: AIR,
            entries,
        };
        let mut editor = ChunkEditor::new_streaming_overworld(pos, 0, vec![snap]).map_err(show)?;
        let props_fn = |state: BlockState| -> BlockLightProps {
            if state == AIR {
                BlockLightProps::TRANSPARENT
            } else if state == OAK_LEAVES {
                BlockLightProps {
                    opacity: 1,
                    emission: 0,
                }
            } else if state == OAK_PLANKS {
                BlockLightProps {
                    opacity: 0,
                    emission: 14,
                }
            } else {
                BlockLightProps::OPAQUE
            }
        };

        let biomes = [[0_i32; 64]; 24];
        let mut credits = ProjectionCredits {
            cells: CHUNK_CELLS * 8,
            comparisons: CHUNK_CELLS * 64 * 8,
        };
        let limits = MappedChunkLimits {
            maximum_entries: FULL_DEPTH_REGION_ENTRIES,
            maximum_output_bytes: MAXIMUM_CHUNK_BYTES,
            ground_cover_id: Some(SHORT_GRASS_WIRE_ID),
            leaves_id: Some(TEST_OAK_LEAVES_WIRE_ID),
            block_entity_types: &[],
        };
        let frame_limits = FrameLimits {
            maximum_body_bytes: MAXIMUM_CHUNK_BYTES * 2,
            maximum_length_prefix_bytes: 5,
        };

        let raw_real = render_mapped_editor_chunk_with_light(
            &editor,
            pos,
            &map,
            &catalogue,
            &biomes,
            limits,
            props_fn,
            &mut credits,
        )
        .map_err(show)?;

        // Light cache must now hold (pos, rev=0) and uniform render must NOT collide with real-light cache.
        let cached_light = editor
            .cached_chunk_light(pos)
            .ok_or_else(|| "expected cached light".to_owned())?;
        assert_eq!(cached_light.sky_light(0, 80, 0), 15);
        assert_eq!(cached_light.sky_light(8, 12, 8), 0);
        assert_eq!(cached_light.sky_light(2, 70, 2), 14);
        assert_eq!(cached_light.block_light(8, 11, 8), 14);
        assert_eq!(cached_light.block_light(9, 11, 8), 13);

        let raw_uniform = render_mapped_editor_chunk(
            &editor,
            pos,
            &map,
            &catalogue,
            &biomes,
            MappedChunkLimits {
                maximum_entries: FULL_DEPTH_REGION_ENTRIES,
                maximum_output_bytes: MAXIMUM_CHUNK_BYTES,
                ground_cover_id: Some(SHORT_GRASS_WIRE_ID),
                leaves_id: Some(TEST_OAK_LEAVES_WIRE_ID),
                block_entity_types: &[],
            },
            &mut credits,
        )
        .map_err(show)?;
        assert_ne!(raw_real.as_ref(), raw_uniform.as_ref());

        // Compressed helper caches and roundtrips exact real-light payload.
        let comp_first = stage_single_editor_chunk_compressed_with_light(
            &editor,
            pos,
            &map,
            &catalogue,
            &biomes,
            MappedChunkLimits {
                maximum_entries: FULL_DEPTH_REGION_ENTRIES,
                maximum_output_bytes: MAXIMUM_CHUNK_BYTES,
                ground_cover_id: Some(SHORT_GRASS_WIRE_ID),
                leaves_id: Some(TEST_OAK_LEAVES_WIRE_ID),
                block_entity_types: &[],
            },
            256,
            frame_limits,
            props_fn,
            &mut credits,
        )
        .map_err(show)?;
        let comp_hit = stage_single_editor_chunk_compressed_with_light(
            &editor,
            pos,
            &map,
            &catalogue,
            &biomes,
            MappedChunkLimits {
                maximum_entries: FULL_DEPTH_REGION_ENTRIES,
                maximum_output_bytes: MAXIMUM_CHUNK_BYTES,
                ground_cover_id: Some(SHORT_GRASS_WIRE_ID),
                leaves_id: Some(TEST_OAK_LEAVES_WIRE_ID),
                block_entity_types: &[],
            },
            256,
            frame_limits,
            props_fn,
            &mut credits,
        )
        .map_err(show)?;
        assert!(Arc::ptr_eq(&comp_first, &comp_hit));

        let decoded_frame = decode_compressed(&comp_first, 256, frame_limits)
            .map_err(show)?
            .ok_or_else(|| "expected frame".to_owned())?;
        assert_eq!(decoded_frame.id, CHUNK_WITH_LIGHT_PACKET_ID);
        assert_eq!(decoded_frame.payload.as_ref(), raw_real.as_ref());

        // Decode the light tail inside raw_real and verify masks & arrays roundtrip cleanly.
        let payload = raw_real.as_ref();
        let geometry = ChunkGeometry::new(-64, 384).map_err(show)?;
        let light_encoded = encode_chunk_light_bytes(&cached_light).map_err(show)?;
        let light_offset = payload
            .len()
            .checked_sub(light_encoded.len())
            .ok_or_else(|| "light tail length".to_owned())?;
        assert_eq!(&payload[light_offset..], light_encoded.as_slice());
        let decoded_light = decode_light(
            &payload[light_offset..],
            geometry,
            SemanticLimits {
                maximum_bytes: MAXIMUM_CHUNK_BYTES,
            },
        )
        .map_err(show)?;
        assert_eq!(decoded_light.masks(), cached_light.masks());
        assert_eq!(decoded_light.sky_count(), cached_light.sky_arrays().len());
        assert_eq!(
            decoded_light.block_count(),
            cached_light.block_arrays().len()
        );
        // Verify heightmap/sections prefix parses up to block_entity_count(0) + light_offset.
        let (_hm_count, hm_len) = decode_varint(&payload[8..]).map_err(show)?;
        assert!(hm_len >= 1);

        // Removing the emitter via editor.apply invalidates light_cache and clears block light.
        editor
            .apply(BlockCommand {
                position: BlockPos { x: 8, y: 11, z: 8 },
                expected: OAK_PLANKS,
                replacement: AIR,
            })
            .map_err(show)?;
        assert!(editor.cached_chunk_light(pos).is_none());
        let relit = editor
            .chunk_light_or_compute(pos, props_fn)
            .ok_or_else(|| "expected relit".to_owned())?;
        assert_eq!(relit.block_y_mask(), 0);
        assert_eq!(relit.empty_block_y_mask(), ALL_LIGHT_LAYERS_MASK);
        Ok(())
    }

    #[test]
    fn wire_section_packer_supports_5bit_and_6bit_palettes() -> Result<(), String> {
        use ironleaf_java::section_wire::decode_block_palette;

        for (palette_len, expected_bits, expected_words) in
            [(20_usize, 5_u8, 342_usize), (40, 6, 410)]
        {
            let wire_palette: Vec<i32> = (0..palette_len as i32).collect();
            let mut indices = [0_u8; 4096];
            let mut expected_ids = [0_i32; 4096];
            for (cell, slot) in indices.iter_mut().enumerate() {
                let pi = cell % palette_len;
                *slot = pi as u8;
                expected_ids[cell] = wire_palette[pi];
            }
            let biomes = [0_i32; 64];
            let mut out = Vec::new();
            let mut cached_biomes = None;
            emit_wire_section(
                4096,
                0,
                &wire_palette,
                &indices,
                &biomes,
                &mut out,
                &mut cached_biomes,
            )
            .map_err(show)?;

            // Layout: 4B counts, then block palette (`bits` + palette + packed u64s), then 2B biome (0, 0).
            assert_eq!(out[4], expected_bits);
            let block_payload = &out[4..out.len() - 2];
            let decoded = decode_block_palette(
                block_payload,
                SectionLimits {
                    maximum_bytes: 8192,
                    maximum_cells: 4096,
                    maximum_comparisons: 4096 * 256,
                },
            )
            .map_err(show)?;
            assert_eq!(decoded, expected_ids);
            // Verify exact word count (1B bits + 1B len + palette_len*1B ids + expected_words*8B).
            assert_eq!(block_payload.len(), 2 + palette_len + expected_words * 8);
        }
        Ok(())
    }

    #[test]
    fn water_chunk_encodes_nonzero_fluid_count_on_wire() -> Result<(), String> {
        use crate::normal_region::{WATER, WATER_WIRE_ID};
        use ironleaf_wire::primitive::decode_varint;

        let states = [
            StateMapping {
                state: AIR,
                external_id: 0,
            },
            StateMapping {
                state: STONE,
                external_id: 1,
            },
            StateMapping {
                state: WATER,
                external_id: WATER_WIRE_ID,
            },
        ];
        let map = StateRegistryMap::new(
            &states,
            MapLimits {
                maximum_entries: states.len(),
            },
        )
        .map_err(show)?;
        let catalogue = FiniteBlockCatalogue::new(0, &[0, 1, WATER_WIRE_ID])
            .map_err(show)?
            .with_fluid_id(WATER_WIRE_ID)
            .map_err(show)?;

        // Section 7 (y = 48..=63): 16x16x2 = 512 water blocks + stone floor -> Indirect fluidCount=512.
        // Section 6 (y = 32..=47): full uniform water -> SingleValue fluidCount=4096.
        let mut entries = Vec::new();
        for z in 0..16_u8 {
            for x in 0..16_u8 {
                for y in 32..=47 {
                    entries.push((LocalBlockPos { x, y, z }, WATER));
                }
                entries.push((LocalBlockPos { x, y: 48, z }, STONE));
                entries.push((LocalBlockPos { x, y: 49, z }, WATER));
                entries.push((LocalBlockPos { x, y: 50, z }, WATER));
            }
        }
        entries.sort_by_key(|(p, _)| *p);
        let pos = ChunkPos { x: 0, z: 0 };
        let editor = ChunkEditor::new_streaming_overworld(
            pos,
            0,
            vec![ChunkSnapshot {
                position: pos,
                default_state: AIR,
                entries,
            }],
        )
        .map_err(show)?;
        let biomes = [[0_i32; 64]; 24];
        let mut credits = ProjectionCredits {
            cells: CHUNK_CELLS,
            comparisons: CHUNK_CELLS * map.len(),
        };
        let payload = render_mapped_editor_chunk(
            &editor,
            pos,
            &map,
            &catalogue,
            &biomes,
            MappedChunkLimits {
                maximum_entries: FULL_DEPTH_REGION_ENTRIES,
                maximum_output_bytes: MAXIMUM_CHUNK_BYTES,
                ground_cover_id: None,
                leaves_id: None,
                block_entity_types: &[],
            },
            &mut credits,
        )
        .map_err(show)?;

        // Locate sections array right after chunk coords (8B) + heightmaps.
        let bytes = payload.as_ref();
        let (hm_count, hm_varint_len) = decode_varint(&bytes[8..]).map_err(show)?;
        let mut cursor = 8 + hm_varint_len;
        for _ in 0..hm_count {
            let (_, kind_len) = decode_varint(&bytes[cursor..]).map_err(show)?;
            cursor += kind_len;
            let (longs, len_len) = decode_varint(&bytes[cursor..]).map_err(show)?;
            cursor += len_len + (longs as usize) * 8;
        }
        let (sec_byte_len, sec_len_len) = decode_varint(&bytes[cursor..]).map_err(show)?;
        cursor += sec_len_len;
        let sec_slice = &bytes[cursor..cursor + sec_byte_len as usize];

        let mut sec_off = 0_usize;
        let mut found_fluid_counts = Vec::new();
        for section_idx in 0..CHUNK_SECTION_COUNT {
            let non_empty = i16::from_be_bytes([sec_slice[sec_off], sec_slice[sec_off + 1]]);
            let fluid_count = i16::from_be_bytes([sec_slice[sec_off + 2], sec_slice[sec_off + 3]]);
            if section_idx == 6 || section_idx == 7 {
                found_fluid_counts.push((section_idx, non_empty, fluid_count));
            }
            sec_off += 4;
            // Skip block paletted container + biome paletted container.
            for _container in 0..2 {
                let bits = sec_slice[sec_off];
                sec_off += 1;
                if bits == 0 {
                    let (_, id_len) = decode_varint(&sec_slice[sec_off..]).map_err(show)?;
                    sec_off += id_len;
                } else {
                    let (pal_len, pal_var_len) =
                        decode_varint(&sec_slice[sec_off..]).map_err(show)?;
                    sec_off += pal_var_len;
                    for _ in 0..pal_len {
                        let (_, id_len) = decode_varint(&sec_slice[sec_off..]).map_err(show)?;
                        sec_off += id_len;
                    }
                    let cells = if _container == 0 {
                        4096_usize
                    } else {
                        64_usize
                    };
                    let lanes = 64 / usize::from(bits);
                    let words = cells.div_ceil(lanes);
                    sec_off += words * 8;
                }
            }
        }
        assert_eq!(sec_off, sec_slice.len());
        assert_eq!(found_fluid_counts, vec![(6, 4096, 4096), (7, 768, 512)]);
        Ok(())
    }

    #[test]
    fn mapped_editor_chunk_emits_block_entities_for_chest_and_furnace() -> Result<(), String> {
        use ironleaf_wire::primitive::decode_varint;

        let states = [
            StateMapping {
                state: AIR,
                external_id: 0,
            },
            StateMapping {
                state: STONE,
                external_id: 1,
            },
            StateMapping {
                state: OAK_PLANKS,
                external_id: 5544,
            },
            StateMapping {
                state: BEDROCK,
                external_id: 6884,
            },
        ];
        let map = StateRegistryMap::new(
            &states,
            MapLimits {
                maximum_entries: states.len(),
            },
        )
        .map_err(show)?;
        let catalogue = FiniteBlockCatalogue::new(0, &[0, 1, 5544, 6884]).map_err(show)?;

        let pos = ChunkPos { x: 0, z: 0 };
        let mut entries = vec![
            (LocalBlockPos { x: 3, y: 64, z: 5 }, OAK_PLANKS),
            (LocalBlockPos { x: 11, y: 70, z: 2 }, BEDROCK),
        ];
        entries.sort_by_key(|(p, _)| *p);
        let editor = ChunkEditor::new_streaming_overworld(
            pos,
            0,
            vec![ChunkSnapshot {
                position: pos,
                default_state: AIR,
                entries,
            }],
        )
        .map_err(show)?;
        let biomes = [[0_i32; 64]; 24];
        let mut credits = ProjectionCredits {
            cells: CHUNK_CELLS * 4,
            comparisons: CHUNK_CELLS * map.len() * 4,
        };
        let payload = render_mapped_editor_chunk(
            &editor,
            pos,
            &map,
            &catalogue,
            &biomes,
            MappedChunkLimits {
                maximum_entries: FULL_DEPTH_REGION_ENTRIES,
                maximum_output_bytes: MAXIMUM_CHUNK_BYTES,
                ground_cover_id: None,
                leaves_id: None,
                block_entity_types: &[(5544, 1), (6884, 0)],
            },
            &mut credits,
        )
        .map_err(show)?;

        let bytes = payload.as_ref();
        let (hm_count, hm_varint_len) = decode_varint(&bytes[8..]).map_err(show)?;
        let mut cursor = 8 + hm_varint_len;
        for _ in 0..hm_count {
            let (_, kind_len) = decode_varint(&bytes[cursor..]).map_err(show)?;
            cursor += kind_len;
            let (longs, len_len) = decode_varint(&bytes[cursor..]).map_err(show)?;
            cursor += len_len + (longs as usize) * 8;
        }
        let (sec_byte_len, sec_len_len) = decode_varint(&bytes[cursor..]).map_err(show)?;
        cursor += sec_len_len + sec_byte_len as usize;

        let (be_count, be_len_len) = decode_varint(&bytes[cursor..]).map_err(show)?;
        cursor += be_len_len;
        assert_eq!(be_count, 2);

        let mut parsed = Vec::new();
        for _ in 0..be_count {
            let packed_xz = bytes[cursor];
            let y = i16::from_be_bytes([bytes[cursor + 1], bytes[cursor + 2]]);
            cursor += 3;
            let (type_id, type_len) = decode_varint(&bytes[cursor..]).map_err(show)?;
            cursor += type_len;
            assert_eq!(bytes[cursor], 0);
            cursor += 1;
            parsed.push((packed_xz, y, type_id));
        }
        assert_eq!(parsed, vec![((3 << 4) | 5, 64, 1), ((11 << 4) | 2, 70, 0)]);
        Ok(())
    }
}

#[cfg(test)]
mod vanilla_chunk_tests {
    use super::*;
    use crate::edit_owner::FULL_DEPTH_REGION_ENTRIES;
    use ironleaf_java::chunk_semantics::{decode_heightmaps, decode_light};
    use ironleaf_model::{MAX_BIOME_ID, MAX_VANILLA_BLOCK_STATE, blocks::default_state_by_name};
    use ironleaf_nbt::views::{ValueView, view_exact};
    use ironleaf_wire::frame::decode_compressed;
    use ironleaf_world::LocalBlockPos;

    fn show<E: core::fmt::Debug>(err: E) -> String {
        format!("{err:?}")
    }

    #[test]
    fn streamed_palette_pairs_handle_mixed_stone_water_air_and_aliases() -> Result<(), String> {
        let pos = ChunkPos { x: -27, z: -3 };
        let geometry = DimensionGeometry::OVERWORLD;
        let biomes = vec![[0; 64]; geometry.section_count];
        let palette = [
            BlockState(1),
            BlockState(0),
            BlockState(89),
            BlockState(1),
            BlockState(105),
        ];
        let encode = |views: &[ChunkSectionView<'_>]| {
            encode_vanilla_chunk_sections(pos, views, &biomes, geometry)
        };
        for count in 1..=palette.len() {
            let mut words = [0_u64; 256];
            let data: [BlockState; 4096] = std::array::from_fn(|i| {
                let row = i >> 4;
                let n = if row % 3 == 0 { row } else { i * 17 + i / 3 };
                let index = n % count;
                words[row] |= (index as u64) << (4 * (i % 16));
                palette[index]
            });
            let mut direct = vec![ChunkSectionView::SingleValue(BlockState(0)); biomes.len()];
            let mut packed = direct.clone();
            for section in [0, 1, 8, 23] {
                direct[section] = ChunkSectionView::Direct {
                    data: &data,
                    non_default: 0,
                };
                packed[section] = ChunkSectionView::Indirect {
                    palette: &palette,
                    bits_per_entry: 4,
                    data: &words,
                    non_default: 0,
                };
            }
            assert!(encode(&packed).map_err(show)? == encode(&direct).map_err(show)?);
            packed[0] = ChunkSectionView::Indirect {
                palette: &palette,
                bits_per_entry: 4,
                data: &[u64::MAX; 256],
                non_default: 0,
            };
            assert!(matches!(
                encode(&packed),
                Err(CandidateChunkError::Section(SectionError::PaletteIndex))
            ));
        }
        Ok(())
    }

    #[test]
    fn streamed_palette_uniform_rows_match_direct_and_check_bounds() -> Result<(), String> {
        let pos = ChunkPos { x: -120, z: 411 };
        let geometry = DimensionGeometry::OVERWORLD;
        let biomes = vec![[0; 64]; geometry.section_count];
        let mut palette = Vec::new();
        for name in [
            "air",
            "water",
            "stone",
            "short_grass",
            "oak_leaves",
            "chest",
            "water",
        ] {
            let state = default_state_by_name(name).ok_or(name)?;
            palette.push(BlockState(state.0));
        }
        let mut words = [0_u64; 256];
        let data: [BlockState; 4096] = std::array::from_fn(|i| {
            let row = i / 16;
            let key = if row % 7 == 0 { i } else { row };
            let index = key % palette.len();
            words[row] |= (index as u64) << (4 * (i % 16));
            palette[index]
        });
        let mut views = vec![ChunkSectionView::SingleValue(BlockState(0)); biomes.len()];
        views[3] = ChunkSectionView::Direct {
            data: &data,
            non_default: 0,
        };
        let encode = |views: &[ChunkSectionView<'_>]| {
            encode_vanilla_chunk_sections(pos, views, &biomes, geometry)
        };
        let direct = encode(&views).map_err(show)?;
        views[3] = ChunkSectionView::Indirect {
            palette: &palette,
            bits_per_entry: 4,
            data: &words,
            non_default: 0,
        };
        assert!(encode(&views).map_err(show)? == direct);
        views[3] = ChunkSectionView::Indirect {
            palette: &palette,
            bits_per_entry: 4,
            data: &[u64::MAX; 256],
            non_default: 0,
        };
        assert!(matches!(
            encode(&views),
            Err(CandidateChunkError::Section(SectionError::PaletteIndex))
        ));
        Ok(())
    }

    #[test]
    fn streamed_palette_matches_expanded_wire_bytes_and_metadata() -> Result<(), String> {
        let pos = ChunkPos { x: 412, z: -300 };
        let geometry = DimensionGeometry::OVERWORLD;
        let biomes: Vec<[i32; 64]> = (0..geometry.section_count)
            .map(|i| std::array::from_fn(|j| (j % [1, 5, 64][i % 3]) as i32))
            .collect();
        for bits in 1..=8 {
            let width = 1 << bits;
            let lanes = 64 / usize::from(bits);
            let mut palette: Vec<_> = (0..width)
                .map(|i| BlockState(((i * 31) % 3000) as u32))
                .collect();
            if width > 4 {
                palette[2] = palette[1];
            }
            let mut words = vec![0_u64; 4096_usize.div_ceil(lanes)];
            let data: [BlockState; 4096] = std::array::from_fn(|i| {
                let index = (i * 59 + 1) % (width - usize::from(width == 32));
                words[i / lanes] |= (index as u64) << (i % lanes * usize::from(bits));
                palette[index]
            });
            let mut indirect = vec![ChunkSectionView::SingleValue(BlockState(0)); biomes.len()];
            let mut direct = indirect.clone();
            for index in [2, 3, 4, 5] {
                indirect[index] = ChunkSectionView::Indirect {
                    palette: &palette,
                    bits_per_entry: bits,
                    data: &words,
                    non_default: 0,
                };
                direct[index] = ChunkSectionView::Direct {
                    data: &data,
                    non_default: 0,
                };
            }
            let encode = |views: &[ChunkSectionView<'_>]| {
                encode_vanilla_chunk_sections(pos, views, &biomes, geometry).map_err(show)
            };
            assert!(
                encode(&indirect)? == encode(&direct)?,
                "storage bits={bits}"
            );
        }
        let invalid = vec![[67; 64]; geometry.section_count];
        let air = vec![ChunkSectionView::SingleValue(BlockState(0)); invalid.len()];
        assert!(encode_vanilla_chunk_sections(pos, &air, &invalid, geometry).is_err());
        Ok(())
    }

    #[test]
    fn vanilla_sections_support_over_256_states_and_67_biomes_across_geometries()
    -> Result<(), String> {
        // 1. Overworld 24-section chunk with >300 unique states (16-bit Direct) & 67 biomes (7-bit Direct).
        let pos = ChunkPos { x: -2, z: 3 };
        let mut entries = Vec::new();
        for i in 0..320_u32 {
            let x = (i % 16) as u8;
            let z = ((i / 16) % 16) as u8;
            let y = (i / 256) as i32; // section 4 (y = 0..16)
            let state = BlockState(((i * 97) % (MAX_VANILLA_BLOCK_STATE + 1)).max(1));
            entries.push((LocalBlockPos { x, y, z }, state));
        }
        entries.sort_by_key(|(p, _)| *p);
        let editor = ChunkEditor::new_vanilla_streaming_with_geometry(
            DimensionGeometry::OVERWORLD,
            pos,
            0,
            vec![ChunkSnapshot {
                position: pos,
                default_state: BlockState(0),
                entries,
            }],
        )
        .map_err(show)?;

        let mut biomes = vec![[0_i32; 64]; 24];
        for (i, slot) in biomes[4].iter_mut().enumerate() {
            *slot = (i as i32) % (i32::from(MAX_BIOME_ID) + 1);
        }
        let views = editor
            .chunk_section_views(pos)
            .ok_or_else(|| "missing views".to_owned())?;
        let encoded =
            encode_vanilla_chunk_sections(pos, &views, &biomes, DimensionGeometry::OVERWORLD)
                .map_err(show)?;
        let decoded =
            decode_vanilla_chunk_sections(&encoded.sections_bytes, DimensionGeometry::OVERWORLD)
                .map_err(show)?;
        assert_eq!(decoded.len(), 24);
        assert_eq!(decoded[4].biomes[63], 63);
        assert_ne!(decoded[4].blocks[319], 0);

        // 2. Nether 16-section chunk (`0..256`).
        let nether_pos = ChunkPos { x: 0, z: 0 };
        let netherrack = default_state_by_name("netherrack")
            .ok_or_else(|| "missing netherrack".to_owned())?
            .0;
        let nether_editor = ChunkEditor::new_vanilla_streaming_with_geometry(
            DimensionGeometry::NETHER,
            nether_pos,
            0,
            vec![ChunkSnapshot {
                position: nether_pos,
                default_state: BlockState(0),
                entries: vec![(LocalBlockPos { x: 1, y: 120, z: 2 }, BlockState(netherrack))],
            }],
        )
        .map_err(show)?;
        let nether_biomes = vec![[56_i32; 64]; 16];
        let frame_limits = FrameLimits {
            maximum_body_bytes: MAXIMUM_VANILLA_CHUNK_BYTES,
            maximum_length_prefix_bytes: 5,
        };
        let compressed = stage_vanilla_chunk_compressed(
            &nether_editor,
            nether_pos,
            &nether_biomes,
            MAXIMUM_VANILLA_CHUNK_BYTES,
            256,
            frame_limits,
        )
        .map_err(show)?;
        let decoded_frame = decode_compressed(&compressed, 256, frame_limits)
            .map_err(show)?
            .ok_or_else(|| "incomplete frame".to_owned())?;
        assert_eq!(decoded_frame.id, CHUNK_WITH_LIGHT_PACKET_ID);

        let raw = decoded_frame.payload.as_ref();
        let nether_geo = ChunkGeometry::new(0, 256).map_err(show)?;
        let (hm_count, hm_len) = decode_varint(&raw[8..]).map_err(show)?;
        let mut cur = 8 + hm_len;
        for _ in 0..hm_count {
            let (_, kl) = decode_varint(&raw[cur..]).map_err(show)?;
            cur += kl;
            let (longs, ll) = decode_varint(&raw[cur..]).map_err(show)?;
            cur += ll + (longs as usize) * 8;
        }
        let hm_set = decode_heightmaps(
            &raw[8..cur],
            nether_geo,
            SemanticLimits {
                maximum_bytes: MAXIMUM_SEMANTIC_BYTES,
            },
        )
        .map_err(show)?;
        assert_eq!(hm_set.maps().len(), 3);
        let vals = hm_set.maps()[0].values(nether_geo).map_err(show)?;
        assert_eq!(vals[2 * 16 + 1], 121);

        let (sec_len, sec_var_len) = decode_varint(&raw[cur..]).map_err(show)?;
        cur += sec_var_len;
        let dec_nether_secs = decode_vanilla_chunk_sections(
            &raw[cur..cur + sec_len as usize],
            DimensionGeometry::NETHER,
        )
        .map_err(show)?;
        assert_eq!(dec_nether_secs.len(), 16);
        assert_eq!(
            dec_nether_secs[7].blocks[8 * 256 + 2 * 16 + 1],
            netherrack as i32
        );
        cur += sec_len as usize;
        let (be_count, be_var_len) = decode_varint(&raw[cur..]).map_err(show)?;
        assert_eq!(be_count, 0);
        cur += be_var_len;
        let light = decode_light(
            &raw[cur..],
            nether_geo,
            SemanticLimits {
                maximum_bytes: MAXIMUM_SEMANTIC_BYTES,
            },
        )
        .map_err(show)?;
        assert_eq!(light.masks()[0].count_ones() as usize, light.sky_count());
        Ok(())
    }

    #[test]
    fn furnace_network_payloads_use_current_fields() -> Result<(), String> {
        for id in [0, 27, 28] {
            let payload = build_vanilla_block_entity_nbt(
                BlockPos { x: 0, y: 64, z: 1 },
                BlockEntityTypeId(id),
                None,
            );
            let f = ironleaf_storage::region_checkpoint::parse_furnace_block_entity_nbt(&payload)
                .ok_or("missing fields")?;
            assert_eq!(f.cooking_total_time, 200);
            assert_eq!(f.speed_multiplier, 1.0);
            assert!(f.has_recipes_used);
            assert!(
                !payload
                    .windows(8)
                    .any(|w| w == b"BurnTime" || w == b"CookTime")
            );
        }
        Ok(())
    }

    #[test]
    fn vanilla_chunk_serializes_over_64_block_entities_with_full_nbt_and_all_types()
    -> Result<(), String> {
        // Test >64 block entities (100 chests + diverse MC 26.3 BE types) never emit TAG_End 0x00 stub.
        let pos = ChunkPos { x: 0, z: 0 };
        let chest_state = default_state_by_name("chest")
            .ok_or_else(|| "chest".to_owned())?
            .0;
        let sample_blocks = [
            "chest",
            "furnace",
            "blast_furnace",
            "smoker",
            "oak_sign",
            "oak_hanging_sign",
            "spawner",
            "white_banner",
            "skeleton_skull",
            "beehive",
            "campfire",
            "brewing_stand",
            "hopper",
            "dispenser",
            "dropper",
            "lectern",
            "jukebox",
            "enchanting_table",
            "ender_chest",
            "shulker_box",
            "beacon",
            "conduit",
            "decorated_pot",
            "chiseled_bookshelf",
            "crafter",
            "trial_spawner",
            "vault",
            "end_gateway",
        ];
        let mut entries = Vec::new();
        for (idx, name) in sample_blocks.iter().enumerate() {
            let st = default_state_by_name(name)
                .ok_or_else(|| format!("missing {name}"))?
                .0;
            entries.push((
                LocalBlockPos {
                    x: (idx % 16) as u8,
                    y: 64,
                    z: (idx / 16) as u8,
                },
                BlockState(st),
            ));
        }
        // Add 80 extra chests at y=65 so total > 64 (108 total, verifying >64 cap raised to 4096).
        for idx in 0..80_usize {
            entries.push((
                LocalBlockPos {
                    x: (idx % 16) as u8,
                    y: 65,
                    z: (idx / 16) as u8,
                },
                BlockState(chest_state),
            ));
        }
        entries.sort_by_key(|(p, _)| *p);

        let snap = ChunkSnapshot {
            position: pos,
            default_state: BlockState(0),
            entries,
        };
        let biomes = vec![[0_i32; 64]; 24];
        let frame_limits = FrameLimits {
            maximum_body_bytes: MAXIMUM_VANILLA_CHUNK_BYTES,
            maximum_length_prefix_bytes: 5,
        };
        let compressed = stage_vanilla_snapshot_chunk_compressed(
            &snap,
            &[],
            DimensionGeometry::OVERWORLD,
            &biomes,
            &[],
            MAXIMUM_VANILLA_CHUNK_BYTES,
            256,
            frame_limits,
        )
        .map_err(show)?;
        let decoded = decode_compressed(&compressed, 256, frame_limits)
            .map_err(show)?
            .ok_or_else(|| "incomplete".to_owned())?;
        let raw = decoded.payload.as_ref();
        let (hm_count, hm_len) = decode_varint(&raw[8..]).map_err(show)?;
        let mut cur = 8 + hm_len;
        for _ in 0..hm_count {
            let (_, kl) = decode_varint(&raw[cur..]).map_err(show)?;
            cur += kl;
            let (longs, ll) = decode_varint(&raw[cur..]).map_err(show)?;
            cur += ll + (longs as usize) * 8;
        }
        let (sec_len, sec_var_len) = decode_varint(&raw[cur..]).map_err(show)?;
        cur += sec_var_len + sec_len as usize;
        let (be_count, be_var_len) = decode_varint(&raw[cur..]).map_err(show)?;
        cur += be_var_len;
        assert_eq!(be_count as usize, sample_blocks.len() + 80);

        let nbt_limits = NbtLimits {
            maximum_bytes: MAXIMUM_VANILLA_CHUNK_BYTES,
            maximum_depth: 8,
            maximum_tags: 256,
            maximum_collection_length: 64,
            maximum_string_bytes: 256,
        };
        for _ in 0..be_count {
            cur += 3; // packed_xz + y
            let (_type_id, type_len) = decode_varint(&raw[cur..]).map_err(show)?;
            cur += type_len;
            assert_ne!(raw[cur], 0, "vanilla BE must never emit bare TAG_End");
            assert_eq!(raw[cur], 0x0a, "vanilla BE must start with TAG_Compound");
            let parsed =
                ironleaf_nbt::parse_prefix(&raw[cur..], RootMode::UnnamedNetwork, nbt_limits)
                    .map_err(show)?;
            let exact_view = view_exact(
                &raw[cur..cur + parsed.consumed],
                RootMode::UnnamedNetwork,
                nbt_limits,
            )
            .map_err(show)?;
            let ValueView::Compound(cmp) = exact_view.value else {
                return Err("expected compound".to_owned());
            };
            let mut has_id = false;
            for entry in cmp.entries() {
                if entry.map_err(show)?.name == b"id" {
                    has_id = true;
                }
            }
            assert!(has_id);
            cur += parsed.consumed;
        }
        assert_eq!(MAX_VANILLA_CHUNK_BLOCK_ENTITIES, 4096);
        assert_eq!(MAXIMUM_VANILLA_CHUNK_BYTES, 524_288);
        let _ = FULL_DEPTH_REGION_ENTRIES;
        Ok(())
    }

    #[test]
    fn vanilla_chunk_cross_chunk_lighting_has_zero_edge_seams_with_neighbors() -> Result<(), String>
    {
        let torch = default_state_by_name("torch")
            .ok_or_else(|| "missing torch".to_owned())?
            .0;
        let stone = default_state_by_name("stone")
            .ok_or_else(|| "missing stone".to_owned())?
            .0;

        let west = ChunkPos { x: 0, z: 0 };
        let east = ChunkPos { x: 1, z: 0 };

        // Enclosed dark stone room spanning x=15 (west chunk) and x=16..18 (east chunk),
        // with a torch at (15, 10, 8) in the west chunk.
        let mut west_entries = Vec::new();
        let mut east_entries = Vec::new();
        for y in 8..=12 {
            for z in 6..=10 {
                for x in 12..=15_u8 {
                    if y == 8 || y == 12 || z == 6 || z == 10 || x == 12 {
                        west_entries.push((LocalBlockPos { x, y, z }, BlockState(stone)));
                    }
                }
                for x in 0..=3_u8 {
                    if y == 8 || y == 12 || z == 6 || z == 10 || x == 3 {
                        east_entries.push((LocalBlockPos { x, y, z }, BlockState(stone)));
                    }
                }
            }
        }
        west_entries.push((LocalBlockPos { x: 15, y: 10, z: 8 }, BlockState(torch)));
        west_entries.sort_by_key(|(p, _)| *p);
        east_entries.sort_by_key(|(p, _)| *p);

        let west_snap = ChunkSnapshot {
            position: west,
            default_state: BlockState(0),
            entries: west_entries,
        };
        let east_snap = ChunkSnapshot {
            position: east,
            default_state: BlockState(0),
            entries: east_entries,
        };

        let biomes = vec![[0_i32; 64]; 24];
        let frame_limits = FrameLimits {
            maximum_body_bytes: MAXIMUM_VANILLA_CHUNK_BYTES,
            maximum_length_prefix_bytes: 5,
        };

        // Without neighbors, east chunk block light at (0, 10, 8) is 0.
        let isolated = stage_vanilla_snapshot_chunk_compressed(
            &east_snap,
            &[],
            DimensionGeometry::OVERWORLD,
            &biomes,
            &[],
            MAXIMUM_VANILLA_CHUNK_BYTES,
            256,
            frame_limits,
        )
        .map_err(show)?;

        // With west neighbor supplied, east chunk block light at (0, 10, 8) is 13 (torch 14 - 1).
        let with_neighbors = stage_vanilla_snapshot_chunk_compressed(
            &east_snap,
            &[&west_snap],
            DimensionGeometry::OVERWORLD,
            &biomes,
            &[],
            MAXIMUM_VANILLA_CHUNK_BYTES,
            256,
            frame_limits,
        )
        .map_err(show)?;

        assert_ne!(isolated, with_neighbors);

        let dec = decode_compressed(&with_neighbors, 256, frame_limits)
            .map_err(show)?
            .ok_or_else(|| "incomplete".to_owned())?;
        let raw = dec.payload.as_ref();
        let (hm_count, hm_len) = decode_varint(&raw[8..]).map_err(show)?;
        let mut cur = 8 + hm_len;
        for _ in 0..hm_count {
            let (_, kl) = decode_varint(&raw[cur..]).map_err(show)?;
            cur += kl;
            let (longs, ll) = decode_varint(&raw[cur..]).map_err(show)?;
            cur += ll + (longs as usize) * 8;
        }
        let (sec_len, sec_var_len) = decode_varint(&raw[cur..]).map_err(show)?;
        cur += sec_var_len + sec_len as usize;
        let (be_count, be_var_len) = decode_varint(&raw[cur..]).map_err(show)?;
        assert_eq!(be_count, 0);
        cur += be_var_len;

        let geo = ChunkGeometry::new(-64, 384).map_err(show)?;
        let light = decode_light(
            &raw[cur..],
            geo,
            SemanticLimits {
                maximum_bytes: MAXIMUM_SEMANTIC_BYTES,
            },
        )
        .map_err(show)?;
        // Section 4 covers y=0..15 -> light layer 5 (since layer 0 is below -64).
        let set_layers = light.masks()[1];
        let layer_5_bit = 1_u32 << 5;
        assert_ne!(set_layers & layer_5_bit, 0);
        let array_idx = (set_layers & (layer_5_bit - 1)).count_ones() as usize;
        let block_layer = light
            .block_arrays()
            .nth(array_idx)
            .ok_or_else(|| "missing layer 5".to_owned())?;
        // Local (x=0, ly=10, z=8) -> cell = 10*256 + 8*16 + 0 = 2688 -> byte 1344, low nibble.
        let nibble = block_layer[2688 / 2] & 0x0f;
        assert_eq!(nibble, 13);
        Ok(())
    }
}
