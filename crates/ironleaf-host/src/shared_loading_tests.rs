//! Synthetic owner-backed stage tests; no authentication or network.
use super::*;
use ironleaf_integration::{
    bindings::HostPlayerKey,
    section_projection::StateMapping,
    shared_alpha_owner::{SharedAlphaOwner, SharedResidentDeclaration},
    survival_projection::FiniteSurvivalBindings,
    survival_resources::SurvivalResourceProfile,
};
use ironleaf_java::{gameplay::GameplayLimits, gameplay_inventory::InventoryLimits};
use ironleaf_model::{BlockPos, BlockState, ChunkPos};
use ironleaf_sim::{
    crafting::{RecipeRules, SurvivalItems},
    inventory::ItemId,
};
use ironleaf_storage::{
    RecordLimits,
    actors::{ActorRecord, ActorRecordLimits, StoredActor, StoredStack, StoredToolWear},
    host::shared_alpha::{ResumeBundle, SharedBinding, SharedOpenInputs, SharedStore},
    playable::{IdentityEntry, MotionEntry, PlayableLimits, PlayableRecord},
    resources::StoredGroundState,
    shared_alpha_record::*,
};
use ironleaf_world::{ChunkSnapshot, LocalBlockPos, snapshot::SnapshotLimits};
pub(crate) fn limits() -> SurvivalLimits {
    SurvivalLimits {
        maximum_bytes: 65536,
        maximum_ground_items: 16,
        maximum_tool_durability: 100,
        playable: PlayableLimits {
            maximum_bytes: 64000,
            maximum_identities: 2,
            world: SnapshotLimits {
                maximum_bytes: 16000,
                maximum_entries: 1024,
            },
            actors: ActorRecordLimits {
                maximum_bytes: 4096,
                maximum_actors: 2,
                maximum_slots_per_actor: 42,
                maximum_total_slots: 84,
            },
        },
    }
}
fn stack(item: u32, count: u32) -> StoredStack {
    StoredStack {
        item,
        count,
        wear: None,
    }
}
fn tool(item: u32, damage: u32, maximum: u32) -> StoredStack {
    StoredStack {
        item,
        count: 1,
        wear: Some(StoredToolWear { damage, maximum }),
    }
}
pub(crate) fn fixture() -> SharedAlphaRecord {
    let mut a = vec![None; 42];
    a[41] = Some(stack(103, 2));
    a[0] = Some(tool(106, 1, 11));
    let mut b = vec![None; 42];
    b[0] = Some(tool(107, 2, 19));
    let actor = |slot, inventory| StoredActor {
        slot,
        revision: 7,
        position: BlockPos { x: 0, y: 1, z: 0 },
        maximum_stack_count: 64,
        inventory,
    };
    let motion = |slot| MotionEntry {
        slot,
        revision: 7,
        position_bits: [0.5f64.to_bits(), 1f64.to_bits(), 0.5f64.to_bits()],
        vertical_velocity_bits: 0f64.to_bits(),
        jump_delay: 0,
        flags: 1,
    };
    let mut table = [None; 9];
    table[0] = Some(stack(102, 2));
    SharedAlphaRecord {
        playable: PlayableRecord {
            world_id: [5; 16],
            world: ChunkSnapshot {
                position: ChunkPos { x: 0, z: 0 },
                default_state: BlockState(0),
                entries: vec![
                    (LocalBlockPos { x: 0, y: 0, z: 0 }, BlockState(11)),
                    (LocalBlockPos { x: 1, y: 0, z: 0 }, BlockState(12)),
                ],
            },
            actors: ActorRecord {
                entries: vec![actor(0, a), actor(1, b)],
            },
            identities: vec![
                IdentityEntry {
                    key: [1; 16],
                    slot: 0,
                    revision: 7,
                },
                IdentityEntry {
                    key: [2; 16],
                    slot: 1,
                    revision: 7,
                },
            ],
            motions: vec![motion(0), motion(1)],
            resources: None,
        },
        profile: SurvivalProfile {
            binding: [1; 16],
            items: [101, 102, 103, 104, 105, 106, 107],
            states: [0, 11, 12, 13, 14, 15].map(BlockState),
            tool_durability: [11, 19],
            stack_limit: 64,
            protected: vec![],
        },
        ledger: SurvivalLedger {
            revision: 4,
            source: MaterialUnits { wood: 24, stone: 4 },
            destroyed: MaterialUnits::default(),
            tools: [
                ToolBudget {
                    issued: 1,
                    broken: 0,
                    issued_wear: 11,
                    spent_wear: 1,
                },
                ToolBudget {
                    issued: 1,
                    broken: 0,
                    issued_wear: 19,
                    spent_wear: 2,
                },
            ],
        },
        table,
        table_owner: Some([1; 16]),
        ground: StoredGroundState {
            revision: 2,
            tick: 9,
            next_id: 1,
            entries: vec![],
        },
    }
}

use std::{
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};
static NEXT: AtomicU64 = AtomicU64::new(1);
pub(crate) fn temp_root() -> Result<PathBuf, String> {
    let root = std::env::temp_dir().join(format!(
        "ironleaf-b-owner-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    fs::create_dir(&root).map_err(|e| format!("{e:?}"))?;
    Ok(root)
}
pub(crate) fn input(root: PathBuf) -> SharedOpenInputs {
    let saved = fixture();
    SharedOpenInputs {
        root,
        protected_roots: vec![],
        host_limits: RecordLimits {
            maximum_bytes: 16000,
            maximum_entries: 1024,
        },
        record_limits: limits(),
        binding: SharedBinding {
            world_id: saved.playable.world_id,
            identities: saved
                .playable
                .identities
                .iter()
                .map(|value| value.key)
                .collect(),
            chunk: saved.playable.world.position,
            profile: saved.profile,
            source: saved.ledger.source,
            protected_positions: vec![],
        },
    }
}
fn checkpoint_fixture(root: &Path) -> Result<ResumeBundle, String> {
    let fresh = SharedStore::open_fresh(input(root.to_path_buf())).map_err(|e| format!("{e:?}"))?;
    let bundle = fresh.initialize(fixture()).map_err(|e| format!("{e:?}"))?;
    drop(bundle);
    // Exact owned synthetic fixture only: reconcile marker for this test.
    fs::remove_file(root.join(".ironleaf-writer.lock")).map_err(|e| format!("{e:?}"))?;
    SharedStore::open_resume(input(root.to_path_buf()), 1).map_err(|e| format!("{e:?}"))
}
pub(crate) fn remove_fixture(root: &Path) -> Result<(), String> {
    fs::remove_file(root.join(".ironleaf-writer.lock")).map_err(|e| format!("{e:?}"))?;
    fs::remove_file(root.join("shared-alpha.ilxf")).map_err(|e| format!("{e:?}"))?;
    fs::remove_dir(root).map_err(|e| format!("{e:?}"))
}

#[test]
fn actual_stage_failure_success_and_rollback_keep_custody() -> Result<(), String> {
    let root = temp_root()?;
    let other_root = temp_root()?;
    let (mut other, _) = SharedAlphaOwner::resume_operational(checkpoint_fixture(&other_root)?)
        .map_err(|e| format!("{:?}", e.error))?;
    let (mut owner, mut issuer) = SharedAlphaOwner::resume_operational(checkpoint_fixture(&root)?)
        .map_err(|e| format!("{:?}", e.error))?;
    let declaration = SharedResidentDeclaration::new(
        HostPlayerKey([2; 16]),
        3,
        [201, 202, 203, 204, 205, 206, 207],
        InventoryLimits {
            maximum_payload_bytes: 512,
        },
        GameplayLimits {
            maximum_payload_bytes: 64,
        },
    );
    let permit = owner
        .reserve_resident(&mut issuer, declaration)
        .map_err(|e| format!("{e:?}"))?;
    let mut capture = Some(
        owner
            .capture_loading(&permit)
            .map_err(|e| format!("{e:?}"))?,
    );
    let ids = [101, 102, 103, 104, 105, 106, 107];
    let items = SurvivalItems {
        log: ItemId(ids[0]),
        planks: ItemId(ids[1]),
        stick: ItemId(ids[2]),
        table: ItemId(ids[3]),
        cobblestone: ItemId(ids[4]),
        wooden_pickaxe: ItemId(ids[5]),
        stone_pickaxe: ItemId(ids[6]),
    };
    let rules = RecipeRules::new(11, 19, 19).map_err(|e| format!("{e:?}"))?;
    let profile =
        SurvivalResourceProfile::new(items, [0, 11, 12, 13, 14, 15].map(BlockState), rules, 64)
            .map_err(|e| format!("{e:?}"))?;
    let states: Vec<_> = profile
        .states()
        .iter()
        .enumerate()
        .map(|(id, state)| StateMapping {
            state: *state,
            external_id: id as i32,
        })
        .collect();
    let bindings =
        FiniteSurvivalBindings::new(profile, [201, 202, 203, 204, 205, 206, 207], &states)
            .map_err(|e| format!("{e:?}"))?;
    let wrong_bindings =
        FiniteSurvivalBindings::new(profile, [301, 302, 303, 304, 305, 306, 307], &states)
            .map_err(|e| format!("{e:?}"))?;
    let finite = FiniteCandidateChunkLimits {
        maximum_output_bytes: 131_072,
        maximum_cells: crate::candidate_chunk::CHUNK_CELLS,
        maximum_comparisons: crate::candidate_chunk::FINITE_CHUNK_COMPARISONS,
    };
    let mut credits = ProjectionCredits {
        cells: 0,
        comparisons: 0,
    };
    assert!(matches!(
        prepare_shared_loading_stage(
            &other,
            &permit,
            &mut capture,
            &bindings,
            finite,
            &mut credits
        ),
        Err(SharedLoadingStageError::Model(_))
    ));
    assert!(capture.is_some());
    assert_eq!((credits.cells, credits.comparisons), (0, 0));
    assert!(matches!(
        prepare_shared_loading_stage(
            &owner,
            &permit,
            &mut capture,
            &wrong_bindings,
            finite,
            &mut credits
        ),
        Err(SharedLoadingStageError::Model(_))
    ));
    assert!(capture.is_some());
    assert_eq!((credits.cells, credits.comparisons), (0, 0));
    assert!(matches!(
        prepare_shared_loading_stage(
            &owner,
            &permit,
            &mut capture,
            &bindings,
            finite,
            &mut credits
        ),
        Err(SharedLoadingStageError::Chunk(_))
    ));
    assert!(capture.is_some());
    assert_eq!((credits.cells, credits.comparisons), (0, 0));
    credits.cells = crate::candidate_chunk::CHUNK_CELLS;
    credits.comparisons = crate::candidate_chunk::FINITE_CHUNK_COMPARISONS;
    let stage = prepare_shared_loading_stage(
        &owner,
        &permit,
        &mut capture,
        &bindings,
        finite,
        &mut credits,
    )
    .map_err(|e| format!("{e:?}"))?;
    assert!(capture.is_none());
    assert!(stage.center_bytes() > 0);
    let mut stage = Some(stage);
    {
        let stage_ref = stage.as_mut().ok_or("missing stage")?;
        let (_center, mut guard) = stage_ref
            .prepare_parts(&mut owner, &permit)
            .map_err(|e| format!("{e:?}"))?;
        let _frames = guard.prepare_frames().map_err(|e| format!("{e:?}"))?;
    }
    assert!(SharedLoadingStage::rollback(&mut other, &permit, &mut stage).is_err());
    assert!(stage.is_some());
    SharedLoadingStage::rollback(&mut owner, &permit, &mut stage).map_err(|e| format!("{e:?}"))?;
    assert!(stage.is_none());
    let mut recaptured = Some(
        owner
            .capture_loading(&permit)
            .map_err(|e| format!("{e:?}"))?,
    );
    owner
        .rollback_loading(&permit, &mut recaptured)
        .map_err(|e| format!("{e:?}"))?;
    drop(permit);
    drop(owner);
    drop(other);
    remove_fixture(&root)?;
    remove_fixture(&other_root)
}
