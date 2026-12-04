//! Disposable seed-0 Normal surface profile using the authored yard's
//! resource and wire projection. Caves, surfaces and biomes are separate stages.
use super::{exchange, mapping, resource_yard, resource_yard_motion_profile, show};
use crate::yard_policy::YardPolicy;
use ironleaf_host::{
    candidate_bootstrap::CandidateBootstrap, session_custody::MAXIMUM_WORLD_ENTRIES,
    slice::SliceHost,
};
use ironleaf_integration::{
    actors::ActorState,
    edit_owner::ChunkEditor,
    flat_initialization::FlatContext,
    normal_region::{AIR, GRASS, generate_full_depth_region},
};
use ironleaf_java::configuration_exchange::ConfigurationExchange;
use ironleaf_model::{BlockPos, ChunkPos};
use ironleaf_session_policy::SessionPolicy;
use ironleaf_sim::inventory::{Inventory, Stack};
use ironleaf_world::{ChunkSnapshot, normal_surface_preview::materialize_normal_surface_preview};

const SEED: i64 = 0;
const SPRINT_LANE_BLOCKS: usize = 7;

pub(crate) fn assemble_normal_surface_preview(
    policy: SessionPolicy,
    yard_policy: YardPolicy,
) -> Result<(ConfigurationExchange, CandidateBootstrap), String> {
    let mapping = mapping();
    let snapshot = materialize_normal_surface_preview(
        SEED,
        ChunkPos { x: 0, z: 0 },
        mapping.default_state,
        mapping.fill_state,
    )
    .map_err(show)?;
    let spawn = sprint_spawn(&snapshot).ok_or("Normal surface has no supported sprint lane")?;
    let editor = ChunkEditor::new(snapshot, MAXIMUM_WORLD_ENTRIES).map_err(show)?;
    assemble_editor(editor, spawn, policy, yard_policy, true)
}

pub(crate) fn assemble_normal_region_preview(
    policy: SessionPolicy,
    yard_policy: YardPolicy,
) -> Result<(ConfigurationExchange, CandidateBootstrap), String> {
    let center = ChunkPos { x: 0, z: 0 };
    let editor = generate_full_depth_region(SEED, center).map_err(show)?;
    let spawn = region_spawn(&editor).ok_or("Normal region has no supported seam spawn")?;
    assemble_editor(editor, spawn, policy, yard_policy, false)
}

fn region_spawn(editor: &ChunkEditor) -> Option<BlockPos> {
    // Start on the eastmost center column with a clear runway crossing east.
    for z in 1..15 {
        for y in (-63..318).rev() {
            if [15, 16].into_iter().all(|x| {
                editor.block(BlockPos { x, y: y - 1, z }) == Ok(GRASS)
                    && editor.block(BlockPos { x, y, z }) == Ok(AIR)
                    && editor.block(BlockPos { x, y: y + 1, z }) == Ok(AIR)
            }) {
                return Some(BlockPos { x: 15, y, z });
            }
        }
    }
    None
}

fn assemble_editor(
    editor: ChunkEditor,
    spawn: BlockPos,
    policy: SessionPolicy,
    yard_policy: YardPolicy,
    include_starter_kit: bool,
) -> Result<(ConfigurationExchange, CandidateBootstrap), String> {
    let mapping = mapping();
    let mut inventory = Inventory::new(1, 1, 8).map_err(show)?;
    inventory
        .set_slot(0, Some(Stack::new(mapping.item, 8).map_err(show)?))
        .map_err(show)?;
    let host = SliceHost::new_player_custody(
        (
            editor,
            ActorState {
                position: spawn,
                inventory,
            },
        ),
        FlatContext {
            dimension_id: 0,
            biome_id: 0,
            minimum_y: -64,
            maximum_y: 319,
        },
        mapping.fill_state,
        mapping.item,
    )
    .map_err(show)?;
    let bootstrap = resource_yard::stage_resource_yard_with_mode(
        host,
        policy,
        resource_yard_motion_profile()?,
        yard_policy,
        SEED,
        include_starter_kit,
    )?;
    Ok((exchange()?, bootstrap))
}

fn sprint_spawn(snapshot: &ChunkSnapshot) -> Option<BlockPos> {
    let mut tops = [[None; 16]; 16];
    for (cell, _) in &snapshot.entries {
        let top = &mut tops[usize::from(cell.z)][usize::from(cell.x)];
        *top = Some(top.map_or(cell.y, |y: i32| y.max(cell.y)));
    }
    // The preview owns only the center chunk. Leave a full block between
    // the sprint lane and its nearest unloaded edge.
    for (z, row) in tops.iter().enumerate().take(15).skip(1) {
        for x in 1..=15 - SPRINT_LANE_BLOCKS {
            if let Some(y) = row[x]
                && y <= 315
                && row[x..x + SPRINT_LANE_BLOCKS]
                    .iter()
                    .all(|top| *top == Some(y))
            {
                return Some(BlockPos {
                    x: x as i32,
                    y: y + 1,
                    z: z as i32,
                });
            }
        }
    }
    None
}
