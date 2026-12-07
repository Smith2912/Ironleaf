//! Disposable seed-0 Normal surface profile using the authored yard's
//! resource and wire projection. Caves, surfaces and biomes are separate stages.
use super::{budget, exchange, limits, mapping, resource_yard, resource_yard_motion_profile, show};
use crate::yard_policy::YardPolicy;
use ironleaf_host::{
    candidate_bootstrap::{BootstrapSpec, CandidateBootstrap},
    gameplay_slice::RestoredPlayerView,
    session_custody::{MAXIMUM_WORLD_ENTRIES, PLAYER_CUSTODY_SLOTS},
    slice::SliceHost,
};
use ironleaf_integration::{
    actors::ActorState,
    edit_owner::ChunkEditor,
    flat_initialization::FlatContext,
    fractional_survival::FractionalSessionParts,
    mining_resources::MiningResourceSnapshot,
    normal_region::{
        AIR, GRASS, OverworldStreamer, STREAMING_OVERWORLD_RADIUS, generate_full_depth_region,
        is_valid_region_block_state,
    },
    resource_custody::ResourceSessionSnapshot,
};
use ironleaf_java::configuration_exchange::ConfigurationExchange;
use ironleaf_model::{BlockPos, ChunkPos};
use ironleaf_session_policy::SessionPolicy;
use ironleaf_sim::{
    ground_items::{GroundItem, GroundItemsSnapshot},
    ground_locomotion::GroundControls,
    inventory::{Inventory, InventorySession, ItemId, Stack, ToolWear},
    player_motion::MotionSnapshot,
};
use ironleaf_storage::{
    actors::{StoredStack, StoredToolWear},
    region_checkpoint::{
        REGION_INVENTORY_SLOTS, RegionCheckpointV1, StoredRegionGround, StoredRegionGroundItem,
        StoredRegionLedger, StoredRegionMotion,
    },
};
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

pub(crate) fn assemble_overworld_streaming(
    policy: SessionPolicy,
    yard_policy: YardPolicy,
) -> Result<(ConfigurationExchange, CandidateBootstrap), String> {
    assemble_overworld_streaming_with_radius(STREAMING_OVERWORLD_RADIUS, policy, yard_policy)
}

pub(crate) fn assemble_overworld_streaming_with_radius(
    radius: i32,
    policy: SessionPolicy,
    yard_policy: YardPolicy,
) -> Result<(ConfigurationExchange, CandidateBootstrap), String> {
    let center = ChunkPos { x: 0, z: 0 };
    let snapshots = OverworldStreamer::new(SEED)
        .map_err(show)?
        .generate_window(center, radius)
        .map_err(show)?;
    let editor = ChunkEditor::new_streaming_overworld(center, radius, snapshots).map_err(show)?;
    let spawn = region_spawn(&editor).ok_or("Streaming overworld has no supported seam spawn")?;
    assemble_editor(editor, spawn, policy, yard_policy, false)
}

fn validate_checkpoint_common(checkpoint: &RegionCheckpointV1) -> Result<(), String> {
    if checkpoint.seed != SEED {
        return Err("region checkpoint seed mismatch".into());
    }
    if checkpoint.generation == 0 {
        return Err("region checkpoint generation must be nonzero".into());
    }
    if checkpoint.selected_slot >= 9 {
        return Err("region checkpoint selected slot out of range".into());
    }
    if !checkpoint.rotation.iter().all(|value| value.is_finite()) {
        return Err("region checkpoint rotation must be finite".into());
    }
    if PLAYER_CUSTODY_SLOTS != REGION_INVENTORY_SLOTS {
        return Err("region inventory slot layout mismatch".into());
    }
    for &(_, state) in &checkpoint.block_deltas {
        if !is_valid_region_block_state(state) {
            return Err("region checkpoint contains unsupported block state".into());
        }
    }
    Ok(())
}

pub(crate) fn assemble_normal_region_from_checkpoint(
    checkpoint: &RegionCheckpointV1,
    policy: SessionPolicy,
    yard_policy: YardPolicy,
) -> Result<(ConfigurationExchange, CandidateBootstrap), String> {
    let center = ChunkPos { x: 0, z: 0 };
    if checkpoint.center != center {
        return Err("region checkpoint seed or center mismatch".into());
    }
    validate_checkpoint_common(checkpoint)?;
    let mut editor = generate_full_depth_region(SEED, center).map_err(show)?;
    editor
        .apply_region_deltas(&checkpoint.block_deltas, checkpoint.generation)
        .map_err(show)?;
    restore_region_bootstrap(editor, checkpoint, policy, yard_policy, &[])
}

pub(crate) fn assemble_overworld_streaming_from_checkpoint(
    checkpoint: &RegionCheckpointV1,
    policy: SessionPolicy,
    yard_policy: YardPolicy,
) -> Result<(ConfigurationExchange, CandidateBootstrap), String> {
    assemble_overworld_streaming_from_checkpoint_with_radius(
        checkpoint,
        STREAMING_OVERWORLD_RADIUS,
        policy,
        yard_policy,
    )
}

pub(crate) fn assemble_overworld_streaming_from_checkpoint_with_radius(
    checkpoint: &RegionCheckpointV1,
    radius: i32,
    policy: SessionPolicy,
    yard_policy: YardPolicy,
) -> Result<(ConfigurationExchange, CandidateBootstrap), String> {
    validate_checkpoint_common(checkpoint)?;
    let spawn_center = if let Some(motion) = checkpoint.motion {
        if !motion.position.iter().all(|value| value.is_finite()) {
            return Err("region checkpoint motion position must be finite".into());
        }
        ChunkPos {
            x: (motion.position[0].floor() as i32).div_euclid(16),
            z: (motion.position[2].floor() as i32).div_euclid(16),
        }
    } else {
        ironleaf_world::chunk_position(checkpoint.actor_position)
    };
    let snapshots = OverworldStreamer::new(SEED)
        .map_err(show)?
        .generate_window(spawn_center, radius)
        .map_err(show)?;
    let mut editor =
        ChunkEditor::new_streaming_overworld(spawn_center, radius, snapshots).map_err(show)?;
    editor
        .apply_streaming_deltas(&checkpoint.block_deltas, checkpoint.generation)
        .map_err(show)?;

    let material_state = ironleaf_model::BlockState(checkpoint.ledger.material_state);
    let is_surface_mode = material_state == ironleaf_integration::normal_region::SURFACE;
    let has_outer_deltas = checkpoint.block_deltas.iter().any(|delta| {
        let chunk = ironleaf_world::chunk_position(delta.0);
        chunk.x.abs().max(chunk.z.abs()) > 1
    });
    let mut prior_world_totals = Vec::new();
    for old_r in [1_i32, 3_i32, 8_i32] {
        if old_r >= radius {
            continue;
        }
        if old_r == 1 && (checkpoint.center != (ChunkPos { x: 0, z: 0 }) || has_outer_deltas) {
            continue;
        }
        let max_offset = (radius - old_r) as u32;
        if spawn_center.x.abs_diff(checkpoint.center.x) > max_offset
            || spawn_center.z.abs_diff(checkpoint.center.z) > max_offset
        {
            continue;
        }
        let mut old_world = 0_u64;
        for dz in -old_r..=old_r {
            for dx in -old_r..=old_r {
                let chunk = ChunkPos {
                    x: checkpoint.center.x + dx,
                    z: checkpoint.center.z + dz,
                };
                let count = if is_surface_mode {
                    editor
                        .count_chunk_region_breakable(
                            chunk,
                            ironleaf_integration::edit_owner::FULL_DEPTH_REGION_ENTRIES,
                        )
                        .map_err(show)?
                } else {
                    editor
                        .count_chunk_state_entries(
                            chunk,
                            material_state,
                            ironleaf_integration::edit_owner::FULL_DEPTH_REGION_ENTRIES,
                        )
                        .map_err(show)?
                };
                old_world = old_world.saturating_add(count as u64);
            }
        }
        prior_world_totals.push(old_world);
    }

    restore_region_bootstrap(editor, checkpoint, policy, yard_policy, &prior_world_totals)
}

fn restore_region_bootstrap(
    editor: ChunkEditor,
    checkpoint: &RegionCheckpointV1,
    policy: SessionPolicy,
    yard_policy: YardPolicy,
    prior_world_totals: &[u64],
) -> Result<(ConfigurationExchange, CandidateBootstrap), String> {
    let config =
        resource_yard::resource_yard_config_for(yard_policy)?.for_full_depth_region(&editor);
    let profile = config.profile();
    if checkpoint.inventory_max_count != profile.resource_stack_limit() {
        return Err("region checkpoint stack capacity disagrees with yard policy".into());
    }
    if checkpoint.ledger.material_state != profile.material().0
        || checkpoint.ledger.resource_item != profile.resource().0
        || checkpoint.ledger.resource_stack_limit != profile.resource_stack_limit()
        || checkpoint.ledger.tool_item != profile.tool().0
        || checkpoint.ledger.tool_durability != profile.tool_durability()
    {
        return Err("region checkpoint ledger profile disagrees with yard policy".into());
    }
    let mut inventory = Inventory::new(
        PLAYER_CUSTODY_SLOTS,
        PLAYER_CUSTODY_SLOTS,
        checkpoint.inventory_max_count,
    )
    .map_err(show)?;
    for (slot, saved) in checkpoint.slots.iter().copied().enumerate() {
        let stack = saved.map(stack_from_stored).transpose()?;
        inventory.set_slot(slot, stack).map_err(show)?;
    }
    let cursor_stack = checkpoint.cursor.map(stack_from_stored).transpose()?;
    let cursor = InventorySession::with_cursor(cursor_stack);
    let mut ground_entries = Vec::new();
    ground_entries
        .try_reserve_exact(checkpoint.ground.entries.len())
        .map_err(|_| String::from("region checkpoint ground allocation failed"))?;
    for entry in &checkpoint.ground.entries {
        ground_entries.push(GroundItem {
            id: entry.id,
            position: entry.position,
            stack: stack_from_stored(entry.stack)?,
            available_at: entry.available_at,
        });
    }
    let motion_snapshot = checkpoint.motion.map(|motion| MotionSnapshot {
        position: motion.position,
        vertical_velocity: motion.vertical_velocity,
        grounded: motion.grounded,
        jump_held: motion.jump_held,
        jump_delay: motion.jump_delay,
        controls: GroundControls {
            crouching: motion.crouching,
            sprinting: motion.sprinting,
            jump_requested: motion.jump_requested,
        },
    });
    let material_budget = if !prior_world_totals.is_empty() {
        use ironleaf_integration::normal_region::{SURFACE, is_region_resource_item};
        let total_world = if profile.material() == SURFACE {
            editor
                .count_full_depth_region_breakable_entries(
                    ironleaf_integration::edit_owner::FULL_DEPTH_REGION_ENTRIES,
                )
                .map_err(show)?
        } else {
            editor
                .count_state_entries(
                    profile.material(),
                    ironleaf_integration::edit_owner::FULL_DEPTH_REGION_ENTRIES,
                )
                .map_err(show)? as u64
        };
        let mut held_material = 0_u64;
        let is_mat_item = |item| {
            item == profile.resource()
                || (editor.is_disposable_region() && is_region_resource_item(item))
        };
        for stack in inventory
            .slots()
            .iter()
            .flatten()
            .chain(cursor_stack.iter())
        {
            if is_mat_item(stack.item()) {
                held_material = held_material.saturating_add(u64::from(stack.count()));
            }
        }
        for entry in &ground_entries {
            if is_mat_item(entry.stack.item()) {
                held_material = held_material.saturating_add(u64::from(entry.stack.count()));
            }
        }
        let non_world = held_material.saturating_add(checkpoint.ledger.destroyed_material);
        let streaming_expected = total_world.saturating_add(non_world);
        if checkpoint.ledger.material_budget != streaming_expected
            && prior_world_totals.iter().any(|&old_world| {
                old_world.saturating_add(non_world) == checkpoint.ledger.material_budget
            })
        {
            streaming_expected
        } else {
            checkpoint.ledger.material_budget
        }
    } else {
        checkpoint.ledger.material_budget
    };
    let resources = ResourceSessionSnapshot {
        ground: GroundItemsSnapshot {
            revision: checkpoint.ground.revision,
            tick: checkpoint.ground.tick,
            next_id: checkpoint.ground.next_id,
            entries: ground_entries,
        },
        ledger: MiningResourceSnapshot {
            profile,
            revision: checkpoint.ledger.revision,
            material_budget,
            destroyed_material: checkpoint.ledger.destroyed_material,
            tool_budget: checkpoint.ledger.tool_budget,
            spent_wear: checkpoint.ledger.spent_wear,
            broken_tools: checkpoint.ledger.broken_tools,
        },
    };
    let parts = FractionalSessionParts {
        editor,
        actor: ActorState {
            position: checkpoint.actor_position,
            inventory,
        },
        cursor,
        motion: motion_snapshot,
        resources: Some(resources),
    };
    let motion_profile = resource_yard_motion_profile()?;
    let host = SliceHost::restore_region_resource_mode(
        parts,
        FlatContext {
            dimension_id: 0,
            biome_id: 0,
            minimum_y: -64,
            maximum_y: 319,
        },
        config,
        Some((motion_profile, checkpoint.ground.tick)),
        checkpoint.ledger.issued_wear,
        checkpoint.ledger.broken_wear,
    )
    .map_err(show)?
    .with_policy(policy)
    .map_err(show)?;
    let view = RestoredPlayerView {
        selected: checkpoint.selected_slot,
        rotation: checkpoint.rotation,
    };
    let bootstrap = CandidateBootstrap::new_resource_motion_with_view(
        host,
        resource_yard::yard_mapping(),
        resource_yard::tool(),
        BootstrapSpec {
            player_id: 1,
            seed: SEED,
            sea_level: 63,
        },
        limits(),
        &mut budget(),
        Some(view),
    )
    .map_err(show)?;
    Ok((exchange()?, bootstrap))
}

pub(crate) fn capture_region_checkpoint(
    generation: u64,
    player_uuid: [u8; 16],
    parts: &FractionalSessionParts,
    selected_slot: u8,
    rotation: [f32; 2],
    wear_totals: (u64, u64),
) -> Result<RegionCheckpointV1, String> {
    if generation == 0 {
        return Err("region checkpoint generation must be nonzero".into());
    }
    if selected_slot >= 9 {
        return Err("region checkpoint selected slot out of range".into());
    }
    if !rotation.iter().all(|value| value.is_finite()) {
        return Err("region checkpoint rotation must be finite".into());
    }
    let (center, block_deltas) = if parts.editor.is_streaming_overworld() {
        (parts.editor.position(), parts.editor.streaming_deltas())
    } else {
        let center = ChunkPos { x: 0, z: 0 };
        let base = generate_full_depth_region(SEED, center).map_err(show)?;
        let deltas = parts.editor.diff_region_from_base(&base).map_err(show)?;
        (center, deltas)
    };
    let resources = parts
        .resources
        .as_ref()
        .ok_or("region checkpoint resource snapshot missing")?;
    let actor_slots = parts.actor.inventory.slots();
    if actor_slots.len() != REGION_INVENTORY_SLOTS {
        return Err("region checkpoint inventory slot count mismatch".into());
    }
    let mut slots = [None; REGION_INVENTORY_SLOTS];
    for (dst, src) in slots.iter_mut().zip(actor_slots.iter().copied()) {
        *dst = src.map(stored_from_stack);
    }
    let mut ground_entries = Vec::new();
    ground_entries
        .try_reserve_exact(resources.ground.entries.len())
        .map_err(|_| String::from("region checkpoint ground allocation failed"))?;
    for entry in &resources.ground.entries {
        ground_entries.push(StoredRegionGroundItem {
            id: entry.id,
            position: entry.position,
            stack: stored_from_stack(entry.stack),
            available_at: entry.available_at,
        });
    }
    let profile = resources.ledger.profile;
    Ok(RegionCheckpointV1 {
        generation,
        seed: SEED,
        center,
        world_revision: parts.editor.revision(),
        player_uuid,
        actor_position: parts.actor.position,
        selected_slot,
        rotation,
        motion: parts.motion.map(|motion| StoredRegionMotion {
            position: motion.position,
            vertical_velocity: motion.vertical_velocity,
            grounded: motion.grounded,
            jump_held: motion.jump_held,
            jump_delay: motion.jump_delay,
            crouching: motion.controls.crouching,
            sprinting: motion.controls.sprinting,
            jump_requested: motion.controls.jump_requested,
        }),
        inventory_max_count: parts.actor.inventory.max_count(),
        slots,
        cursor: parts.cursor.cursor().map(stored_from_stack),
        ground: StoredRegionGround {
            revision: resources.ground.revision,
            tick: resources.ground.tick,
            next_id: resources.ground.next_id,
            entries: ground_entries,
        },
        ledger: StoredRegionLedger {
            material_state: profile.material().0,
            resource_item: profile.resource().0,
            resource_stack_limit: profile.resource_stack_limit(),
            tool_item: profile.tool().0,
            tool_durability: profile.tool_durability(),
            revision: resources.ledger.revision,
            material_budget: resources.ledger.material_budget,
            destroyed_material: resources.ledger.destroyed_material,
            tool_budget: resources.ledger.tool_budget,
            spent_wear: resources.ledger.spent_wear,
            broken_tools: resources.ledger.broken_tools,
            issued_wear: wear_totals.0,
            broken_wear: wear_totals.1,
        },
        block_deltas,
    })
}

fn stored_from_stack(stack: Stack) -> StoredStack {
    StoredStack {
        item: stack.item().0,
        count: stack.count(),
        wear: stack.wear().map(|wear| StoredToolWear {
            damage: wear.damage(),
            maximum: wear.maximum(),
        }),
    }
}

fn stack_from_stored(stored: StoredStack) -> Result<Stack, String> {
    match stored.wear {
        Some(wear) if stored.count == 1 => Ok(Stack::tool(
            ItemId(stored.item),
            ToolWear::new(wear.damage, wear.maximum).map_err(show)?,
        )),
        Some(_) => Err("stored tool stack count must be 1".into()),
        None => Stack::new(ItemId(stored.item), stored.count).map_err(show),
    }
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

#[cfg(test)]
mod tests {
    use super::*;
    use ironleaf_model::BlockState;

    #[test]
    fn region_checkpoint_roundtrip_and_tampering_refusals() -> Result<(), String> {
        let (_, bootstrap) =
            assemble_normal_region_preview(SessionPolicy::Alpha30, YardPolicy::Material64)?;
        let selected = bootstrap.gameplay().selected_slot();
        let rotation = bootstrap.gameplay().rotation();
        let wear = bootstrap
            .gameplay()
            .host()
            .resource_wear_totals()
            .ok_or("missing wear totals")?;
        let parts = bootstrap.into_session_parts().map_err(show)?;
        let valid = capture_region_checkpoint(1, [0x11; 16], &parts, selected, rotation, wear)?;

        assert!(
            assemble_normal_region_from_checkpoint(
                &valid,
                SessionPolicy::Alpha30,
                YardPolicy::Material64
            )
            .is_ok()
        );

        // YardPolicy capacity disagreement must fail closed.
        assert!(
            assemble_normal_region_from_checkpoint(
                &valid,
                SessionPolicy::Alpha30,
                YardPolicy::Legacy8
            )
            .is_err()
        );

        let mut bad_block = valid.clone();
        bad_block
            .block_deltas
            .push((BlockPos { x: 0, y: 80, z: 0 }, BlockState(99_999)));
        assert!(
            assemble_normal_region_from_checkpoint(
                &bad_block,
                SessionPolicy::Alpha30,
                YardPolicy::Material64
            )
            .is_err()
        );

        let mut bad_slot = valid.clone();
        bad_slot.selected_slot = 9;
        assert!(
            assemble_normal_region_from_checkpoint(
                &bad_slot,
                SessionPolicy::Alpha30,
                YardPolicy::Material64
            )
            .is_err()
        );

        let mut bad_rotation = valid;
        bad_rotation.rotation = [f32::NAN, 0.0];
        assert!(
            assemble_normal_region_from_checkpoint(
                &bad_rotation,
                SessionPolicy::Alpha30,
                YardPolicy::Material64
            )
            .is_err()
        );

        Ok(())
    }
}
