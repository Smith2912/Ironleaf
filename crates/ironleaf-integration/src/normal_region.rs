//! Bounded resident Normal region and private chunk payload staging.
//! Staging uses the qualified Plains-only configuration.
mod vegetation;

use crate::{
    edit_owner::{ChunkEditor, EditError, MAXIMUM_STAGED_WORLD_ENTRIES},
    lifecycle::{UnloadPolicy, UnloadReport},
    loading_chunk::{
        CHUNK_CELLS, CandidateChunkError, MAXIMUM_CHUNK_BYTES, MappedChunkLimits,
        render_mapped_snapshot_chunk,
    },
    mining_rates::OrdinaryHardness,
    section_projection::{
        MapLimits, ProjectionCredits, ProjectionError, StateMapping, StateRegistryMap,
    },
    session::{
        PreparedSessionEdit, SessionCommandResult, SessionError, SessionLimits, WorldSession,
    },
};
use ironleaf_java::{
    core_profile::{CandidateCoreProfile, CoreProfileError},
    section_wire::{FiniteBlockCatalogue, SectionError},
};
use ironleaf_model::{BlockPos, BlockState, ChunkPos};
use ironleaf_sim::{
    BlockCommand, BlockEvent,
    crafting::{FullSurvivalItems, RecipeRules},
    inventory::ItemId,
    mining_tools::{ToolFamily, ToolTier},
};
use ironleaf_world::{
    ChunkSnapshot, SnapshotCaptureError,
    normal_surface_preview::{
        NormalDepthMaterials, NormalSurfacePreviewError, OverworldBiome, OverworldDepthGenerator,
        materialize_normal_depth_preview, materialize_normal_surface_preview,
    },
};

pub const REGION_CHUNKS: usize = 9;
pub const REGION_CHUNK_BIOMES: usize = 24 * 64;
pub const STREAMING_OVERWORLD_RADIUS: i32 = 3;
pub const AIR: BlockState = BlockState(2);
pub const SURFACE: BlockState = BlockState(9);
pub const STONE: BlockState = BlockState(10);
pub const GRASS: BlockState = BlockState(11);
pub const DIRT: BlockState = BlockState(12);
pub const BEDROCK: BlockState = BlockState(13);
pub const OAK_LOG: BlockState = BlockState(14);
pub const OAK_LEAVES: BlockState = BlockState(15);
pub const SHORT_GRASS: BlockState = BlockState(16);
pub const OAK_PLANKS: BlockState = BlockState(17);
pub const CRAFTING_TABLE: BlockState = BlockState(18);
const OAK_LEAVES_WIRE_ID: i32 = 294;
pub const SHORT_GRASS_WIRE_ID: i32 = 2363;
pub(crate) const FULL_DEPTH_BREAKABLE_STATES: [BlockState; 9] = [
    SURFACE,
    STONE,
    GRASS,
    DIRT,
    OAK_LOG,
    OAK_LEAVES,
    SHORT_GRASS,
    OAK_PLANKS,
    CRAFTING_TABLE,
];
const FULL_DEPTH_MATERIALS: NormalDepthMaterials = NormalDepthMaterials {
    air: AIR,
    stone: STONE,
    grass: GRASS,
    dirt: DIRT,
    bedrock: BEDROCK,
};
pub const COBBLESTONE_ITEM: ItemId = ItemId(23);
pub const STONE_PICKAXE_ITEM: ItemId = ItemId(24);
pub const DIRT_ITEM: ItemId = ItemId(25);
pub const OAK_LOG_ITEM: ItemId = ItemId(26);
pub const OAK_SAPLING_ITEM: ItemId = ItemId(27);
pub const STICK_ITEM: ItemId = ItemId(28);
pub const APPLE_ITEM: ItemId = ItemId(29);
pub const OAK_PLANKS_ITEM: ItemId = ItemId(30);
pub const CRAFTING_TABLE_ITEM: ItemId = ItemId(31);
pub const WOODEN_SHOVEL_ITEM: ItemId = ItemId(32);
pub const WOODEN_PICKAXE_ITEM: ItemId = ItemId(33);
pub const WOODEN_AXE_ITEM: ItemId = ItemId(34);
pub const STONE_SHOVEL_ITEM: ItemId = ItemId(35);
pub const STONE_AXE_ITEM: ItemId = ItemId(36);
pub const REGION_MENU_OPEN_ID: i32 = 0x3c;
pub const REGION_MENU_CLOSE_CLIENT_ID: i32 = 0x11;
pub const REGION_MENU_CLOSE_SERVER_ID: i32 = 0x13;
pub const REGION_CRAFTING_MENU_TYPE_ID: i32 = 12;

// Exact Java 26.3 global block state IDs. Grass uses snowy=false.
const PROTECTED_TERRAIN: [(BlockState, i32); 8] = [
    (STONE, 1),
    (GRASS, 9),
    (DIRT, 10),
    (BEDROCK, 88),
    (OAK_LOG, 140),
    (OAK_LEAVES, OAK_LEAVES_WIRE_ID),
    (OAK_PLANKS, 15),
    (CRAFTING_TABLE, 6866),
];

/// Solid placement supports outside the finite cobblestone harvest policy.
pub fn protected_terrain_state_id(state: BlockState) -> Option<i32> {
    PROTECTED_TERRAIN
        .iter()
        .find(|(material, _)| *material == state)
        .map(|&(_, id)| id)
}

pub fn region_terrain_state_id(state: BlockState) -> Option<i32> {
    if state == SHORT_GRASS {
        Some(SHORT_GRASS_WIRE_ID)
    } else {
        protected_terrain_state_id(state)
    }
}

/// Finite breakable block set in the disposable Plains region preview.
pub const fn is_region_breakable(state: BlockState) -> bool {
    matches!(
        state.0,
        v if v == SURFACE.0
            || v == STONE.0
            || v == GRASS.0
            || v == DIRT.0
            || v == OAK_LOG.0
            || v == OAK_LEAVES.0
            || v == SHORT_GRASS.0
            || v == OAK_PLANKS.0
            || v == CRAFTING_TABLE.0
    )
}

/// Complete valid block state set for disposable Plains region persistence deltas.
pub const fn is_valid_region_block_state(state: BlockState) -> bool {
    state.0 == AIR.0 || state.0 == BEDROCK.0 || is_region_breakable(state)
}

/// Blocks that may be replaced in place during placement in the Plains region.
pub const fn is_region_replaceable(state: BlockState) -> bool {
    state.0 == SHORT_GRASS.0
}

/// Non-cobblestone resource items admitted in the disposable Plains region.
pub const fn is_region_resource_item(item: ItemId) -> bool {
    matches!(
        item.0,
        v if v == DIRT_ITEM.0
            || v == OAK_LOG_ITEM.0
            || v == OAK_SAPLING_ITEM.0
            || v == STICK_ITEM.0
            || v == APPLE_ITEM.0
            || v == OAK_PLANKS_ITEM.0
            || v == CRAFTING_TABLE_ITEM.0
    )
}

/// Exact MC 26.3 wire item IDs for disposable Plains region drops & crafted items.
pub const fn region_wire_item_id(item: ItemId) -> Option<i32> {
    match item.0 {
        v if v == DIRT_ITEM.0 => Some(55),
        v if v == OAK_LOG_ITEM.0 => Some(163),
        v if v == OAK_SAPLING_ITEM.0 => Some(77),
        v if v == STICK_ITEM.0 => Some(1060),
        v if v == APPLE_ITEM.0 => Some(1007),
        v if v == OAK_PLANKS_ITEM.0 => Some(63),
        v if v == CRAFTING_TABLE_ITEM.0 => Some(405),
        _ => None,
    }
}

/// Plains region items that place a block (model state + MC 26.3 block state ID).
pub const fn region_placeable_block(item: ItemId) -> Option<(BlockState, i32)> {
    match item.0 {
        v if v == DIRT_ITEM.0 => Some((DIRT, 10)),
        v if v == OAK_LOG_ITEM.0 => Some((OAK_LOG, 140)),
        v if v == OAK_PLANKS_ITEM.0 => Some((OAK_PLANKS, 15)),
        v if v == CRAFTING_TABLE_ITEM.0 => Some((CRAFTING_TABLE, 6866)),
        _ => None,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RegionToolSpec {
    pub item: ItemId,
    pub wire_id: i32,
    pub family: ToolFamily,
    pub tier: ToolTier,
    pub durability: u32,
}

pub const fn region_tool_spec(item: ItemId) -> Option<RegionToolSpec> {
    match item.0 {
        v if v == WOODEN_SHOVEL_ITEM.0 => Some(RegionToolSpec {
            item: WOODEN_SHOVEL_ITEM,
            wire_id: 1026,
            family: ToolFamily::Shovel,
            tier: ToolTier::Wood,
            durability: 59,
        }),
        v if v == WOODEN_PICKAXE_ITEM.0 => Some(RegionToolSpec {
            item: WOODEN_PICKAXE_ITEM,
            wire_id: 1027,
            family: ToolFamily::Pickaxe,
            tier: ToolTier::Wood,
            durability: 59,
        }),
        v if v == WOODEN_AXE_ITEM.0 => Some(RegionToolSpec {
            item: WOODEN_AXE_ITEM,
            wire_id: 1028,
            family: ToolFamily::Axe,
            tier: ToolTier::Wood,
            durability: 59,
        }),
        v if v == STONE_SHOVEL_ITEM.0 => Some(RegionToolSpec {
            item: STONE_SHOVEL_ITEM,
            wire_id: 1036,
            family: ToolFamily::Shovel,
            tier: ToolTier::Stone,
            durability: 131,
        }),
        v if v == STONE_PICKAXE_ITEM.0 => Some(RegionToolSpec {
            item: STONE_PICKAXE_ITEM,
            wire_id: 1037,
            family: ToolFamily::Pickaxe,
            tier: ToolTier::Stone,
            durability: 131,
        }),
        v if v == STONE_AXE_ITEM.0 => Some(RegionToolSpec {
            item: STONE_AXE_ITEM,
            wire_id: 1038,
            family: ToolFamily::Axe,
            tier: ToolTier::Stone,
            durability: 131,
        }),
        _ => None,
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RegionBlockMiningSpec {
    pub hardness: OrdinaryHardness,
    pub effective: Option<ToolFamily>,
    pub requires_correct_tool: bool,
}

pub const fn region_block_mining_spec(state: BlockState) -> Option<RegionBlockMiningSpec> {
    match state.0 {
        v if v == STONE.0 => Some(RegionBlockMiningSpec {
            hardness: OrdinaryHardness::Timed(1.5),
            effective: Some(ToolFamily::Pickaxe),
            requires_correct_tool: true,
        }),
        v if v == SURFACE.0 => Some(RegionBlockMiningSpec {
            hardness: OrdinaryHardness::Timed(2.0),
            effective: Some(ToolFamily::Pickaxe),
            requires_correct_tool: true,
        }),
        v if v == GRASS.0 => Some(RegionBlockMiningSpec {
            hardness: OrdinaryHardness::Timed(0.6),
            effective: Some(ToolFamily::Shovel),
            requires_correct_tool: false,
        }),
        v if v == DIRT.0 => Some(RegionBlockMiningSpec {
            hardness: OrdinaryHardness::Timed(0.5),
            effective: Some(ToolFamily::Shovel),
            requires_correct_tool: false,
        }),
        v if v == OAK_LOG.0 => Some(RegionBlockMiningSpec {
            hardness: OrdinaryHardness::Timed(2.0),
            effective: Some(ToolFamily::Axe),
            requires_correct_tool: false,
        }),
        v if v == OAK_PLANKS.0 => Some(RegionBlockMiningSpec {
            hardness: OrdinaryHardness::Timed(2.0),
            effective: Some(ToolFamily::Axe),
            requires_correct_tool: false,
        }),
        v if v == CRAFTING_TABLE.0 => Some(RegionBlockMiningSpec {
            hardness: OrdinaryHardness::Timed(2.5),
            effective: Some(ToolFamily::Axe),
            requires_correct_tool: false,
        }),
        v if v == OAK_LEAVES.0 => Some(RegionBlockMiningSpec {
            hardness: OrdinaryHardness::Timed(0.2),
            effective: None,
            requires_correct_tool: false,
        }),
        v if v == SHORT_GRASS.0 => Some(RegionBlockMiningSpec {
            hardness: OrdinaryHardness::Instant,
            effective: None,
            requires_correct_tool: false,
        }),
        _ => None,
    }
}

pub fn region_full_survival_items() -> FullSurvivalItems {
    FullSurvivalItems {
        log: OAK_LOG_ITEM,
        planks: OAK_PLANKS_ITEM,
        stick: STICK_ITEM,
        table: CRAFTING_TABLE_ITEM,
        cobblestone: COBBLESTONE_ITEM,
        wooden_shovel: WOODEN_SHOVEL_ITEM,
        wooden_pickaxe: WOODEN_PICKAXE_ITEM,
        wooden_axe: WOODEN_AXE_ITEM,
        stone_shovel: STONE_SHOVEL_ITEM,
        stone_pickaxe: STONE_PICKAXE_ITEM,
        stone_axe: STONE_AXE_ITEM,
    }
}

pub fn region_recipe_rules() -> RecipeRules {
    let Ok(rules) = RecipeRules::new(59, 131, 131) else {
        unreachable!()
    };
    rules
}

fn splitmix64(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9e37_79b9_7f4a_7c15);
    x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    x ^ (x >> 31)
}

/// Deterministic Plains block-drop selection for region blocks given the held tool.
pub fn region_harvest_drop(
    block: BlockState,
    held: Option<ItemId>,
    pos: BlockPos,
    resource_revision: u64,
) -> Option<ItemId> {
    match block {
        b if b == STONE || b == SURFACE => held
            .and_then(region_tool_spec)
            .is_some_and(|tool| tool.family == ToolFamily::Pickaxe)
            .then_some(COBBLESTONE_ITEM),
        b if b == DIRT || b == GRASS => Some(DIRT_ITEM),
        b if b == OAK_LOG => Some(OAK_LOG_ITEM),
        b if b == OAK_PLANKS => Some(OAK_PLANKS_ITEM),
        b if b == CRAFTING_TABLE => Some(CRAFTING_TABLE_ITEM),
        b if b == OAK_LEAVES => {
            let mut state = resource_revision;
            for component in [pos.x, pos.y, pos.z] {
                state = splitmix64(state ^ (i64::from(component) as u64));
            }
            match splitmix64(state) % 1000 {
                0..50 => Some(OAK_SAPLING_ITEM),
                50..70 => Some(STICK_ITEM),
                70..75 => Some(APPLE_ITEM),
                _ => None,
            }
        }
        _ => None,
    }
}

#[derive(Debug)]
pub enum NormalRegionError {
    CoordinateOverflow,
    UnavailableResident(ChunkPos),
    MissingBiomes(ChunkPos),
    InvalidEdit,
    OutputBudget,
    AllocationCapacity,
    Generation(NormalSurfacePreviewError),
    Session(SessionError),
    Editor(EditError),
    Capture(SnapshotCaptureError),
    Profile(CoreProfileError),
    Mapping(ProjectionError),
    Catalogue(SectionError),
    Chunk(CandidateChunkError),
}

#[derive(Debug)]
pub struct NormalRegion {
    center: ChunkPos,
    world: WorldSession,
}

#[derive(Debug)]
pub struct StagedRegionChunk {
    pub position: ChunkPos,
    pub revision: u64,
    pub payload: Vec<u8>,
}

#[must_use = "commit the accepted edit or drop the candidate without publishing"]
pub struct PreparedRegionEdit<'a> {
    edit: PreparedSessionEdit<'a>,
}

impl PreparedRegionEdit<'_> {
    pub fn event(&self) -> BlockEvent {
        self.edit.event()
    }

    pub fn occupied_after(&self, position: BlockPos) -> Option<bool> {
        occupancy(position, |pos| self.edit.block_after(pos).ok())
    }

    pub fn commit(self) -> SessionCommandResult {
        self.edit.commit()
    }
}

/// Split the staged chunks at packet boundaries for an ordered loading exchange.
/// The byte allowance covers chunk payloads. The caller still owns framing,
/// any bootstrap packets and the per-batch acknowledgement.
pub fn group_chunk_payloads(
    chunks: &[StagedRegionChunk],
    maximum_payload_bytes: usize,
) -> Result<Vec<&[StagedRegionChunk]>, NormalRegionError> {
    if chunks.len() != REGION_CHUNKS
        || chunks
            .iter()
            .any(|chunk| chunk.payload.len() > maximum_payload_bytes)
    {
        return Err(NormalRegionError::OutputBudget);
    }
    let mut groups = Vec::new();
    groups
        .try_reserve_exact(chunks.len())
        .map_err(|_| NormalRegionError::AllocationCapacity)?;
    let mut first = 0;
    let mut remaining = maximum_payload_bytes;
    for (index, chunk) in chunks.iter().enumerate() {
        if chunk.payload.len() > remaining {
            groups.push(&chunks[first..index]);
            first = index;
            remaining = maximum_payload_bytes;
        }
        remaining -= chunk.payload.len();
    }
    groups.push(&chunks[first..]);
    Ok(groups)
}

impl NormalRegion {
    /// Explicit all-or-nothing generation and admission of the nine residents.
    /// No store is opened and no read triggers generation.
    pub fn generate(seed: i64, center: ChunkPos) -> Result<Self, NormalRegionError> {
        let positions = positions(center)?;
        let mut world = WorldSession::new_disposable(SessionLimits {
            maximum_resident_chunks: REGION_CHUNKS,
            maximum_entries_per_chunk: MAXIMUM_STAGED_WORLD_ENTRIES,
            maximum_total_entries: REGION_CHUNKS * MAXIMUM_STAGED_WORLD_ENTRIES,
            maximum_commands_per_step: 1,
        })
        .map_err(NormalRegionError::Session)?;
        for position in positions {
            let mut snapshot = materialize_normal_surface_preview(seed, position, AIR, SURFACE)
                .map_err(NormalRegionError::Generation)?;
            let mut tops = [[i32::MIN; 16]; 16];
            for (cell, _) in &snapshot.entries {
                let top = &mut tops[usize::from(cell.z)][usize::from(cell.x)];
                *top = (*top).max(cell.y);
            }
            for (cell, state) in &mut snapshot.entries {
                if cell.y < tops[usize::from(cell.z)][usize::from(cell.x)] {
                    *state = STONE;
                }
            }
            world
                .create_snapshot(snapshot)
                .map_err(NormalRegionError::Session)?;
        }
        Ok(Self { center, world })
    }

    pub fn world(&self) -> &WorldSession {
        &self.world
    }

    /// Move generation custody into the editor used by the private player.
    /// The staging world is consumed before a session can use the editor.
    pub fn into_editor(self, maximum_entries: usize) -> Result<ChunkEditor, NormalRegionError> {
        let mut snapshots = Vec::new();
        snapshots
            .try_reserve_exact(REGION_CHUNKS)
            .map_err(|_| NormalRegionError::AllocationCapacity)?;
        for position in positions(self.center)? {
            let resident = self
                .world
                .resident(position)
                .ok_or(NormalRegionError::UnavailableResident(position))?;
            snapshots.push(
                resident
                    .capture_projection_source(maximum_entries)
                    .map_err(NormalRegionError::Capture)?,
            );
        }
        ChunkEditor::new_disposable_region(self.center, snapshots, maximum_entries)
            .map_err(NormalRegionError::Editor)
    }

    pub fn apply_step(
        &mut self,
        commands: &[BlockCommand],
    ) -> Result<Vec<SessionCommandResult>, NormalRegionError> {
        if commands.len() > 1 || commands.iter().any(|command| !valid_command(command)) {
            return Err(NormalRegionError::InvalidEdit);
        }
        self.world
            .apply_step(commands)
            .map_err(NormalRegionError::Session)
    }

    /// Stage a single changed terrain edit and hold the exact resident set.
    /// The actor, material ledger and output must be prepared before commit.
    pub fn prepare_edit(
        &mut self,
        command: BlockCommand,
    ) -> Result<PreparedRegionEdit<'_>, NormalRegionError> {
        if !valid_command(&command) {
            return Err(NormalRegionError::InvalidEdit);
        }
        let edit = self
            .world
            .prepare_changed(command, MAXIMUM_STAGED_WORLD_ENTRIES)
            .map_err(NormalRegionError::Session)?;
        Ok(PreparedRegionEdit { edit })
    }

    /// End custody for one chunk. Subsequent full-region staging refuses the
    /// missing resident until a new region is generated.
    pub fn unload(&mut self, position: ChunkPos) -> Result<UnloadReport, NormalRegionError> {
        self.world
            .unload(position, UnloadPolicy::DiscardDirty)
            .map_err(NormalRegionError::Session)
    }

    pub fn occupied(&self, position: BlockPos) -> Option<bool> {
        occupancy(position, |pos| self.world.block(pos).ok())
    }

    /// Prepare all nine real chunk-data payloads under the exact current biome
    /// profile. The batch remains private until every resident is rendered.
    pub fn stage_chunk_batch(
        &self,
        profile: &CandidateCoreProfile,
        maximum_bytes: usize,
    ) -> Result<Vec<StagedRegionChunk>, NormalRegionError> {
        let plains = ["minecraft:plains"; REGION_CHUNK_BIOMES];
        self.stage_chunk_batch_with_biomes(profile, maximum_bytes, |_| Some(&plains))
    }

    /// Accept semantic names in section order, each section x-fastest, then z,
    /// then quart y. Resolve against this exact configuration's ordered family.
    /// Every resident must supply all quart cells; missing names are errors.
    pub fn stage_chunk_batch_with_biomes<'a>(
        &self,
        profile: &CandidateCoreProfile,
        maximum_bytes: usize,
        biomes: impl Fn(ChunkPos) -> Option<&'a [&'a str; REGION_CHUNK_BIOMES]>,
    ) -> Result<Vec<StagedRegionChunk>, NormalRegionError> {
        stage_region_chunk_batch(
            self.center,
            profile,
            MAXIMUM_STAGED_WORLD_ENTRIES,
            maximum_bytes,
            biomes,
            |position| {
                let editor = self
                    .world
                    .resident(position)
                    .ok_or(NormalRegionError::UnavailableResident(position))?;
                let snapshot = editor
                    .capture_projection_source(MAXIMUM_STAGED_WORLD_ENTRIES)
                    .map_err(NormalRegionError::Capture)?;
                Ok((snapshot, editor.revision()))
            },
        )
    }
}

/// Generate and admit full-height density for the nine disposable residents.
/// The client renderer and all player actions borrow the returned editor.
pub fn generate_full_depth_region(
    seed: i64,
    center: ChunkPos,
) -> Result<ChunkEditor, NormalRegionError> {
    let mut snapshots = Vec::new();
    snapshots
        .try_reserve_exact(REGION_CHUNKS)
        .map_err(|_| NormalRegionError::AllocationCapacity)?;
    for position in positions(center)? {
        let snapshot = materialize_normal_depth_preview(seed, position, FULL_DEPTH_MATERIALS)
            .map_err(NormalRegionError::Generation)?;
        snapshots.push(snapshot);
    }
    vegetation::decorate(seed, center, &mut snapshots)?;
    ChunkEditor::new_full_depth_region(center, snapshots).map_err(NormalRegionError::Editor)
}

/// Deterministic streaming overworld base-chunk generator.
/// The 3x3 origin around `(0, 0)` matches `generate_full_depth_region`; chunks outside it
/// are biome-classified and decorated within their single-chunk footprint.
#[derive(Debug)]
pub struct OverworldStreamer {
    generator: OverworldDepthGenerator,
    origin_region: [ChunkSnapshot; REGION_CHUNKS],
}

impl OverworldStreamer {
    pub fn new(seed: i64) -> Result<Self, NormalRegionError> {
        let mut generator =
            OverworldDepthGenerator::new(seed).map_err(NormalRegionError::Generation)?;
        let origin = ChunkPos { x: 0, z: 0 };
        let mut snapshots = Vec::new();
        snapshots
            .try_reserve_exact(REGION_CHUNKS)
            .map_err(|_| NormalRegionError::AllocationCapacity)?;
        for position in positions(origin)? {
            let snapshot = generator
                .materialize_depth_chunk(position, FULL_DEPTH_MATERIALS, OverworldBiome::Plains)
                .map_err(NormalRegionError::Generation)?;
            snapshots.push(snapshot);
        }
        vegetation::decorate(seed, origin, &mut snapshots)?;
        let origin_region: [ChunkSnapshot; REGION_CHUNKS] = snapshots
            .try_into()
            .map_err(|_| NormalRegionError::AllocationCapacity)?;
        Ok(Self {
            generator,
            origin_region,
        })
    }

    pub fn seed(&self) -> i64 {
        self.generator.seed()
    }

    pub fn generate_base_chunk(
        &mut self,
        position: ChunkPos,
    ) -> Result<ChunkSnapshot, NormalRegionError> {
        if let Some(cached) = self
            .origin_region
            .iter()
            .find(|snapshot| snapshot.position == position)
        {
            return Ok(cached.clone());
        }
        let biome = self
            .generator
            .classify_biome(position)
            .map_err(NormalRegionError::Generation)?;
        let mut snapshot = self
            .generator
            .materialize_depth_chunk(position, FULL_DEPTH_MATERIALS, biome)
            .map_err(NormalRegionError::Generation)?;
        vegetation::decorate_streaming_chunk(self.seed(), biome, &mut snapshot)?;
        Ok(snapshot)
    }

    pub fn generate_window(
        &mut self,
        center: ChunkPos,
        radius: i32,
    ) -> Result<Vec<ChunkSnapshot>, NormalRegionError> {
        if radius < 0 {
            return Err(NormalRegionError::CoordinateOverflow);
        }
        let side_i32 = radius
            .checked_mul(2)
            .and_then(|v| v.checked_add(1))
            .ok_or(NormalRegionError::CoordinateOverflow)?;
        let side = usize::try_from(side_i32).map_err(|_| NormalRegionError::CoordinateOverflow)?;
        let count = side
            .checked_mul(side)
            .ok_or(NormalRegionError::CoordinateOverflow)?;
        let mut snapshots = Vec::new();
        snapshots
            .try_reserve_exact(count)
            .map_err(|_| NormalRegionError::AllocationCapacity)?;
        for dz in -radius..=radius {
            let z = center
                .z
                .checked_add(dz)
                .ok_or(NormalRegionError::CoordinateOverflow)?;
            z.checked_mul(16)
                .and_then(|origin| origin.checked_add(19))
                .ok_or(NormalRegionError::CoordinateOverflow)?;
            for dx in -radius..=radius {
                let x = center
                    .x
                    .checked_add(dx)
                    .ok_or(NormalRegionError::CoordinateOverflow)?;
                x.checked_mul(16)
                    .and_then(|origin| origin.checked_add(19))
                    .ok_or(NormalRegionError::CoordinateOverflow)?;
                snapshots.push(self.generate_base_chunk(ChunkPos { x, z })?);
            }
        }
        Ok(snapshots)
    }
}

/// Stage the initial 3x3 inner chunk batch around a streaming overworld editor's spawn center.
pub fn stage_initial_streaming_chunk_batch(
    editor: &ChunkEditor,
    profile: &CandidateCoreProfile,
    maximum_bytes: usize,
) -> Result<Vec<StagedRegionChunk>, NormalRegionError> {
    if !editor.is_streaming_overworld() {
        return Err(NormalRegionError::UnavailableResident(editor.position()));
    }
    stage_disposable_editor_chunk_batch(editor, profile, maximum_bytes)
}

/// Stage a single resident chunk from an active region or streaming editor.
pub fn stage_single_editor_chunk(
    editor: &ChunkEditor,
    position: ChunkPos,
    profile: &CandidateCoreProfile,
    maximum_bytes: usize,
) -> Result<StagedRegionChunk, NormalRegionError> {
    if !editor.is_disposable_region() || !editor.contains_chunk(position) {
        return Err(NormalRegionError::UnavailableResident(position));
    }
    let renderer = RegionChunkRenderer::new()?;
    let snapshot = editor
        .capture_resident_projection_source(position, editor.entry_ceiling())
        .map_err(NormalRegionError::Capture)?;
    let plains = ["minecraft:plains"; REGION_CHUNK_BIOMES];
    renderer.render(
        position,
        editor.revision(),
        &snapshot,
        &plains,
        profile,
        editor.entry_ceiling(),
        maximum_bytes.min(MAXIMUM_CHUNK_BYTES),
    )
}

/// Stage from the same editor that will own private player actions.
pub fn stage_disposable_editor_chunk_batch(
    editor: &ChunkEditor,
    profile: &CandidateCoreProfile,
    maximum_bytes: usize,
) -> Result<Vec<StagedRegionChunk>, NormalRegionError> {
    if !editor.is_disposable_region() {
        return Err(NormalRegionError::UnavailableResident(editor.position()));
    }
    let plains = ["minecraft:plains"; REGION_CHUNK_BIOMES];
    stage_region_chunk_batch(
        editor.position(),
        profile,
        editor.entry_ceiling(),
        maximum_bytes,
        |_| Some(&plains),
        |position| {
            let snapshot = editor
                .capture_resident_projection_source(position, editor.entry_ceiling())
                .map_err(NormalRegionError::Capture)?;
            Ok((snapshot, editor.revision()))
        },
    )
}

struct RegionChunkRenderer {
    map: StateRegistryMap,
    catalogue: FiniteBlockCatalogue,
}

impl RegionChunkRenderer {
    fn new() -> Result<Self, NormalRegionError> {
        let [stone, grass, dirt, bedrock, log, leaves, planks, table] = PROTECTED_TERRAIN;
        let states = [
            (AIR, 0),
            (SURFACE, 14),
            stone,
            grass,
            dirt,
            bedrock,
            log,
            leaves,
            planks,
            table,
            (SHORT_GRASS, SHORT_GRASS_WIRE_ID),
        ]
        .map(|(state, external_id)| StateMapping { state, external_id });
        let map = StateRegistryMap::new(
            &states,
            MapLimits {
                maximum_entries: states.len(),
            },
        )
        .map_err(NormalRegionError::Mapping)?;
        let catalogue = FiniteBlockCatalogue::new(0, &states.map(|entry| entry.external_id))
            .map_err(NormalRegionError::Catalogue)?;
        Ok(Self { map, catalogue })
    }

    #[expect(clippy::too_many_arguments)]
    fn render(
        &self,
        position: ChunkPos,
        revision: u64,
        snapshot: &ChunkSnapshot,
        names: &[&str; REGION_CHUNK_BIOMES],
        profile: &CandidateCoreProfile,
        maximum_entries: usize,
        maximum_output_bytes: usize,
    ) -> Result<StagedRegionChunk, NormalRegionError> {
        let mut biome_sections = [[0; 64]; 24];
        for (id, name) in biome_sections.iter_mut().flatten().zip(names) {
            *id = profile
                .id("minecraft:worldgen/biome", name)
                .map_err(NormalRegionError::Profile)?
                .wire_id();
        }
        let payload = render_mapped_snapshot_chunk(
            snapshot,
            &self.map,
            &self.catalogue,
            &biome_sections,
            MappedChunkLimits {
                maximum_entries,
                maximum_output_bytes,
                ground_cover_id: Some(SHORT_GRASS_WIRE_ID),
                leaves_id: Some(OAK_LEAVES_WIRE_ID),
            },
            &mut ProjectionCredits {
                cells: CHUNK_CELLS,
                comparisons: CHUNK_CELLS * self.map.len(),
            },
        )
        .map_err(NormalRegionError::Chunk)?;
        Ok(StagedRegionChunk {
            position,
            revision,
            payload,
        })
    }
}

fn stage_region_chunk_batch<'a>(
    center: ChunkPos,
    profile: &CandidateCoreProfile,
    maximum_entries: usize,
    maximum_bytes: usize,
    biomes: impl Fn(ChunkPos) -> Option<&'a [&'a str; REGION_CHUNK_BIOMES]>,
    capture: impl Fn(ChunkPos) -> Result<(ChunkSnapshot, u64), NormalRegionError>,
) -> Result<Vec<StagedRegionChunk>, NormalRegionError> {
    if maximum_bytes > REGION_CHUNKS * MAXIMUM_CHUNK_BYTES {
        return Err(NormalRegionError::OutputBudget);
    }
    let renderer = RegionChunkRenderer::new()?;
    let mut result = Vec::new();
    result
        .try_reserve_exact(REGION_CHUNKS)
        .map_err(|_| NormalRegionError::AllocationCapacity)?;
    let mut remaining = maximum_bytes;
    for position in positions(center)? {
        let (snapshot, revision) = capture(position)?;
        let names = biomes(position).ok_or(NormalRegionError::MissingBiomes(position))?;
        let chunk = renderer.render(
            position,
            revision,
            &snapshot,
            names,
            profile,
            maximum_entries,
            remaining.min(MAXIMUM_CHUNK_BYTES),
        )?;
        remaining -= chunk.payload.len();
        result.push(chunk);
    }
    Ok(result)
}

fn valid_command(command: &BlockCommand) -> bool {
    (-64..320).contains(&command.position.y)
        && matches!(command.expected, AIR | STONE | SURFACE)
        && matches!(command.replacement, AIR | STONE | SURFACE)
}

fn occupancy(
    position: BlockPos,
    block: impl FnOnce(BlockPos) -> Option<BlockState>,
) -> Option<bool> {
    if !(-64..320).contains(&position.y) {
        return None;
    }
    match block(position)? {
        AIR => Some(false),
        STONE | SURFACE => Some(true),
        _ => None,
    }
}

fn positions(center: ChunkPos) -> Result<[ChunkPos; REGION_CHUNKS], NormalRegionError> {
    let mut positions = [center; REGION_CHUNKS];
    let mut index = 1;
    for dz in -1..=1 {
        for dx in -1..=1 {
            if dx == 0 && dz == 0 {
                continue;
            }
            let x = center
                .x
                .checked_add(dx)
                .ok_or(NormalRegionError::CoordinateOverflow)?;
            let z = center
                .z
                .checked_add(dz)
                .ok_or(NormalRegionError::CoordinateOverflow)?;
            positions[index] = ChunkPos { x, z };
            index += 1;
        }
    }
    for coord in positions {
        for axis in [coord.x, coord.z] {
            axis.checked_mul(16)
                .and_then(|origin| origin.checked_add(19))
                .ok_or(NormalRegionError::CoordinateOverflow)?;
        }
    }
    Ok(positions)
}
