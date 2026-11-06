//! Synthetic controlled bootstrap ownership tests; no authentication or I/O.
use super::*;
use crate::candidate_chunk::{CHUNK_CELLS, FINITE_CHUNK_COMPARISONS, FiniteCandidateChunkLimits};
use crate::survival_projection::FiniteSurvivalBindings;
use ironleaf_integration::{
    actors::ActorState,
    edit_owner::ChunkEditor,
    flat_initialization::FlatContext,
    fractional_survival::{ControlledMiningRules, ControlledSurvivalConfig, FractionalSurvival},
    mining_progress::MiningTiming,
    section_projection::StateMapping,
    survival_resources::SurvivalResourceProfile,
};
use ironleaf_java::{gameplay::GameplayLimits, gameplay_inventory::InventoryLimits};
use ironleaf_model::{BlockPos, BlockState, ChunkPos};
use ironleaf_sim::{
    crafting::{RecipeRules, SurvivalItems},
    inventory::{Inventory, ItemId},
    player_motion::MotionProfile,
};
use ironleaf_world::{ChunkSnapshot, LocalBlockPos};

fn show(e: impl std::fmt::Debug) -> String {
    format!("{e:?}")
}
fn fixture() -> Result<(SliceHost, FiniteSurvivalBindings), String> {
    let items = SurvivalItems {
        log: ItemId(101),
        planks: ItemId(102),
        stick: ItemId(103),
        table: ItemId(104),
        cobblestone: ItemId(105),
        wooden_pickaxe: ItemId(106),
        stone_pickaxe: ItemId(107),
    };
    let profile = SurvivalResourceProfile::new(
        items,
        [0, 10, 11, 12, 13, 14].map(BlockState),
        RecipeRules::new(11, 19, 23).map_err(show)?,
        64,
    )
    .map_err(show)?
    .with_protected_solid(BlockState(99))
    .map_err(show)?;
    let mut entries = Vec::new();
    for x in 0..16 {
        for z in 0..16 {
            entries.push((LocalBlockPos { x, y: 0, z }, BlockState(99)));
        }
    }
    entries.sort_by_key(|entry| entry.0);
    let editor = ChunkEditor::new(
        ChunkSnapshot {
            position: ChunkPos { x: 0, z: 0 },
            default_state: BlockState(0),
            entries,
        },
        4096,
    )
    .map_err(show)?;
    let timing = MiningTiming::new(1, 1).map_err(show)?;
    let config = ControlledSurvivalConfig::new(profile).with_mining(ControlledMiningRules {
        log: timing,
        wooden_stone: timing,
        stone_stone: timing,
        pickup_delay: 0,
    });
    let mut owner = FractionalSurvival::new_controlled(
        editor,
        ActorState {
            position: BlockPos { x: 8, y: 1, z: 8 },
            inventory: Inventory::new(41, 41, 64).map_err(show)?,
        },
        FlatContext {
            dimension_id: 0,
            biome_id: 0,
            minimum_y: 0,
            maximum_y: 15,
        },
        config,
    )
    .map_err(show)?;
    owner
        .enable_motion(MotionProfile::new(0.42, 0.08, 0.98, 1.2).map_err(show)?)
        .map_err(show)?;
    let host =
        SliceHost::from_controlled_owner(owner).map_err(|_| "controlled adoption".to_string())?;
    let states: Vec<_> = [0, 10, 11, 12, 13, 14, 99]
        .into_iter()
        .map(|state| StateMapping {
            state: BlockState(state),
            external_id: state as i32,
        })
        .collect();
    let bindings =
        FiniteSurvivalBindings::new(profile, [101, 102, 103, 104, 105, 106, 107], &states)
            .map_err(show)?;
    Ok((host, bindings))
}
fn limits(
    maximum_bytes: usize,
) -> (
    BootstrapLimits,
    FiniteCandidateChunkLimits,
    ProjectionCredits,
) {
    (
        BootstrapLimits {
            maximum_bytes,
            chunk: CandidateChunkLimits {
                maximum_output_bytes: 131072,
                maximum_cells: CHUNK_CELLS,
                maximum_comparisons: 196608,
            },
            gameplay: GameplaySliceLimits {
                gameplay: GameplayLimits {
                    maximum_payload_bytes: 64,
                },
                inventory: InventoryLimits {
                    maximum_payload_bytes: 512,
                },
            },
        },
        FiniteCandidateChunkLimits {
            maximum_output_bytes: 131072,
            maximum_cells: CHUNK_CELLS,
            maximum_comparisons: FINITE_CHUNK_COMPARISONS,
        },
        ProjectionCredits {
            cells: CHUNK_CELLS,
            comparisons: FINITE_CHUNK_COMPARISONS,
        },
    )
}
fn attempt(maximum_bytes: usize) -> Result<Box<ControlledBootstrapFailure<SliceHost>>, String> {
    let (host, bindings) = fixture()?;
    let (limits, finite, mut credits) = limits(maximum_bytes);
    let before = (credits.cells, credits.comparisons);
    let result = CandidateBootstrap::new_controlled_motion_lossless(
        host,
        bindings,
        MenuWireDeclaration::new(0x7e, 0x7f, 0x13, 9).map_err(show)?,
        BootstrapSpec {
            player_id: 1,
            seed: 0,
            sea_level: 0,
        },
        limits,
        finite,
        &mut credits,
    );
    assert_eq!((credits.cells, credits.comparisons), before);
    match result {
        Err(failure) => Ok(failure),
        Ok(_) => Err("expected refusal".into()),
    }
}
#[test]
fn early_limit_refusal_retains_original_authority_and_credits() -> Result<(), String> {
    let failure = attempt(MAXIMUM_BOOTSTRAP_BYTES + 1)?;
    assert!(matches!(failure.error, Some(BootstrapError::InvalidLimits)));
    let authority = failure.authority.as_ref().ok_or("authority")?;
    assert_eq!(
        authority.actor().map_err(show)?.position,
        BlockPos { x: 8, y: 1, z: 8 }
    );
    assert!(failure.gameplay.is_none());
    assert!(failure.removed.iter().all(Option::is_none));
    Ok(())
}
#[test]
fn late_output_limit_retains_gameplay_removed_packets_and_credits() -> Result<(), String> {
    let failure = attempt(1)?;
    assert!(
        matches!(failure.error, Some(BootstrapError::OutputLimit)),
        "actual refusal: {:?}",
        failure.error
    );
    assert!(failure.authority.is_none());
    assert!(failure.gameplay.is_some());
    let first = failure.removed[0].as_ref().ok_or("first packet")?;
    let inventory = if first.id == 0x12 {
        assert!(failure.removed[1].is_none());
        first
    } else {
        failure.removed[1].as_ref().ok_or("inventory packet")?
    };
    assert_eq!(inventory.id, 0x12);
    assert_eq!(
        failure.removed[2].as_ref().ok_or("selected packet")?.id,
        0x6b
    );
    assert_eq!(
        failure.removed[3].as_ref().ok_or("position packet")?.id,
        0x49
    );
    for packet in [
        inventory,
        failure.removed[2].as_ref().ok_or("selected packet")?,
        failure.removed[3].as_ref().ok_or("position packet")?,
    ] {
        assert!(!packet.as_bytes().is_empty());
    }
    let gameplay = failure.gameplay.as_ref().ok_or("gameplay")?;
    assert_eq!(gameplay.queued_outputs(), 0);
    assert_eq!(
        gameplay.host().actor().map_err(show)?.position,
        BlockPos { x: 8, y: 1, z: 8 }
    );
    Ok(())
}

#[test]
fn snapshot_chunk_matches_original_editor_payload_and_credit() -> Result<(), String> {
    let (host, bindings) = fixture()?;
    let profile = CandidateCoreProfile::new().map_err(show)?;
    let context = CandidateChunkContext {
        minimum_y: -64,
        height: 384,
        dimension: profile
            .id("minecraft:dimension_type", "minecraft:overworld")
            .map_err(show)?,
        biome: profile
            .id("minecraft:worldgen/biome", "minecraft:plains")
            .map_err(show)?,
        fill_state: bindings.profile().states()[2],
    };
    let (_, finite, mut direct_credit) = limits(MAXIMUM_BOOTSTRAP_BYTES);
    let mut snapshot_credit = direct_credit;
    let source = host
        .editor()
        .capture_projection_source(ironleaf_integration::edit_owner::MAXIMUM_STAGED_WORLD_ENTRIES)
        .map_err(show)?;
    let expected = crate::candidate_chunk::render_candidate_chunk_with_catalogue(
        host.editor(),
        context,
        &bindings,
        finite,
        &mut direct_credit,
    )
    .map_err(show)?;
    let actual = crate::candidate_chunk::render_shared_snapshot_chunk(
        &source,
        context,
        &bindings,
        finite,
        &mut snapshot_credit,
    )
    .map_err(show)?;
    assert_eq!(actual, expected.payload());
    assert_eq!(
        (snapshot_credit.cells, snapshot_credit.comparisons),
        (direct_credit.cells, direct_credit.comparisons)
    );
    let mut invalid = source;
    invalid.entries.reverse();
    let (_, _, mut invalid_credit) = limits(MAXIMUM_BOOTSTRAP_BYTES);
    let before = (invalid_credit.cells, invalid_credit.comparisons);
    assert!(
        crate::candidate_chunk::render_shared_snapshot_chunk(
            &invalid,
            context,
            &bindings,
            finite,
            &mut invalid_credit
        )
        .is_err()
    );
    assert_eq!((invalid_credit.cells, invalid_credit.comparisons), before);
    Ok(())
}
