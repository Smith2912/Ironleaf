//! Original host admission assertions, compiled and linked without execution.
use ironleaf_integration::{
    actor_sweep::{ActorSweepCredits, ActorSweepLimits},
    actors::{ActorLimits, ActorState, Actors},
    block_selection::{CatalogLimits, LocalBox, ShapeCatalog, ShapeEntry},
    body_sweep::{SweepCredits, SweepError, SweepLimits},
    occupancy::{BodyBox, BodyCatalog, BodyCatalogError, BodyCatalogLimits, TouchPolicy},
    resident_actor_admission::*,
    session::{SessionLimits, WorldSession},
};
use ironleaf_model::{BlockPos, BlockState, ChunkPos};
use ironleaf_sim::{
    BlockCommand,
    inventory::{Inventory, ItemId, Stack},
};
use ironleaf_storage::{RecordLimits, host::HostStore};
use std::{
    fs,
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
};
const POSITION: BlockPos = BlockPos { x: 2, y: 1, z: 2 };
const BODY: BodyBox = BodyBox {
    min: [128; 3],
    max: [896; 3],
};
static NEXT_ROOT: AtomicU64 = AtomicU64::new(1);
fn show(error: impl std::fmt::Debug) -> String {
    format!("{error:?}")
}
struct Root {
    path: PathBuf,
    parent: PathBuf,
}
impl Root {
    fn new() -> Result<Self, String> {
        let parent = fs::canonicalize(std::env::temp_dir()).map_err(show)?;
        for _ in 0..32 {
            #[allow(deprecated, reason = "try_update requires Rust 1.95; retain MSRV 1.85")]
            let id = NEXT_ROOT
                .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |n| n.checked_add(1))
                .map_err(show)?;
            let path = parent.join(format!(
                "ironleaf-admission-m40-{}-{id}",
                std::process::id()
            ));
            match fs::create_dir(&path) {
                Ok(()) => return Ok(Self { path, parent }),
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(error) => return Err(show(error)),
            }
        }
        Err("fixture acquisition exhausted".into())
    }
    fn session(&self) -> Result<WorldSession, String> {
        let mut session = WorldSession::new(
            HostStore::open(
                &self.path,
                RecordLimits {
                    maximum_bytes: 65536,
                    maximum_entries: 16,
                },
            )
            .map_err(show)?,
            SessionLimits {
                maximum_resident_chunks: 1,
                maximum_entries_per_chunk: 16,
                maximum_total_entries: 16,
                maximum_commands_per_step: 4,
            },
        )
        .map_err(show)?;
        session
            .create_empty(ChunkPos { x: 0, z: 0 }, BlockState(0))
            .map_err(show)?;
        Ok(session)
    }
}
impl Drop for Root {
    fn drop(&mut self) {
        // The fixture owns only a freshly created direct child; never run here.
        if let Ok(path) = fs::canonicalize(&self.path) {
            if path.parent() == Some(self.parent.as_path())
                && path.file_name().is_some_and(|name| {
                    name.to_string_lossy()
                        .starts_with("ironleaf-admission-m40-")
                })
            {
                let _ = fs::remove_dir_all(path);
            }
        }
    }
}
fn actors() -> Result<Actors, String> {
    Actors::new(ActorLimits {
        maximum_actors: 2,
        maximum_inventory_slots: 2,
        maximum_stack_count: 10,
    })
    .map_err(show)
}
fn actor() -> Result<ActorState, String> {
    let mut inventory = Inventory::new(2, 2, 10).map_err(show)?;
    inventory
        .set_slot(0, Some(Stack::new(ItemId(7), 3).map_err(show)?))
        .map_err(show)?;
    Ok(ActorState {
        position: POSITION,
        inventory,
    })
}
fn catalog(entries: usize) -> Result<BodyCatalog, String> {
    BodyCatalog::new(
        &[],
        BodyCatalogLimits {
            maximum_entries: entries,
            maximum_boxes_per_actor: 1,
        },
    )
    .map_err(show)
}
fn shapes() -> Result<ShapeCatalog, String> {
    ShapeCatalog::new(
        &[
            ShapeEntry {
                state: BlockState(0),
                boxes: &[],
            },
            ShapeEntry {
                state: BlockState(1),
                boxes: &[LocalBox {
                    min: [0; 3],
                    max: [1024; 3],
                }],
            },
        ],
        CatalogLimits {
            maximum_entries: 2,
            maximum_boxes_per_state: 1,
        },
    )
    .map_err(show)
}
fn policy() -> ResidentActorAdmissionPolicy {
    ResidentActorAdmissionPolicy {
        touch: TouchPolicy::Allows,
        world: SweepLimits {
            maximum_distance_cells: 0,
            maximum_candidate_cells: 8,
            maximum_box_pairs: 8,
        },
        actors: ActorSweepLimits {
            maximum_distance_cells: 0,
            maximum_slots: 2,
            maximum_box_pairs: 8,
        },
    }
}
fn work() -> ResidentActorAdmissionWork {
    ResidentActorAdmissionWork {
        world: SweepCredits {
            cells: 32,
            box_pairs: 32,
        },
        actors: ActorSweepCredits {
            slots: 8,
            box_pairs: 32,
        },
    }
}
#[test]
fn clear_admission_commits_actor_body_and_inventory_together() -> Result<(), String> {
    let root = Root::new()?;
    let session = root.session()?;
    let shapes = shapes()?;
    let mut actors = actors()?;
    let mut bodies = catalog(2)?;
    let mut work = work();
    let report = admit_resident_actor(
        &mut actors,
        &mut bodies,
        &session,
        &shapes,
        actor()?,
        &[BODY],
        policy(),
        &mut work,
    )
    .map_err(show)?;
    assert_eq!(actors.count(), 1);
    assert_eq!(actors.change_revision(), 1);
    assert_eq!(bodies.boxes(report.handle), Some([BODY].as_slice()));
    let view = actors.view(report.handle).map_err(show)?;
    assert_eq!(view.position, POSITION);
    assert_eq!(view.revision, 0);
    assert_eq!(
        view.inventory.slots()[0],
        Some(Stack::new(ItemId(7), 3).map_err(show)?)
    );
    assert_eq!(report.actors.actor_change_revision, 0);
    assert_eq!(session.step(), 0);
    Ok(())
}
#[test]
fn catalog_refusal_returns_inventory_and_leaves_actor_counters_unchanged() -> Result<(), String> {
    let root = Root::new()?;
    let session = root.session()?;
    let shapes = shapes()?;
    let mut actors = actors()?;
    let mut bodies = catalog(0)?;
    let mut work = work();
    let before = work;
    let failure = match admit_resident_actor(
        &mut actors,
        &mut bodies,
        &session,
        &shapes,
        actor()?,
        &[BODY],
        policy(),
        &mut work,
    ) {
        Err(failure) => failure,
        Ok(_) => return Err("expected catalog refusal".into()),
    };
    assert_eq!(
        failure.error,
        ResidentActorAdmissionErrorKind::Catalog(BodyCatalogError::EntryLimit)
    );
    assert_eq!(actors.count(), 0);
    assert_eq!(actors.change_revision(), 0);
    assert_eq!(
        failure.actor.inventory.slots()[0],
        Some(Stack::new(ItemId(7), 3).map_err(show)?)
    );
    assert!(work.world.cells < before.world.cells);
    assert!(work.actors.slots < before.actors.slots);
    let report = admit_resident_actor(
        &mut actors,
        &mut catalog(2)?,
        &session,
        &shapes,
        failure.actor,
        &[BODY],
        policy(),
        &mut work,
    )
    .map_err(show)?;
    assert_eq!(report.handle.generation(), 1);
    assert_eq!(actors.change_revision(), 1);
    Ok(())
}
#[test]
fn world_block_refuses_before_actor_work_and_preserves_incoming_state() -> Result<(), String> {
    let root = Root::new()?;
    let mut session = root.session()?;
    let shapes = shapes()?;
    session
        .apply_step(&[BlockCommand {
            position: POSITION,
            expected: BlockState(0),
            replacement: BlockState(1),
        }])
        .map_err(show)?;
    let mut actors = actors()?;
    let mut bodies = catalog(2)?;
    let mut work = work();
    let before = work;
    let failure = match admit_resident_actor(
        &mut actors,
        &mut bodies,
        &session,
        &shapes,
        actor()?,
        &[BODY],
        policy(),
        &mut work,
    ) {
        Err(failure) => failure,
        Ok(_) => return Err("expected world refusal".into()),
    };
    assert!(matches!(
        failure.error,
        ResidentActorAdmissionErrorKind::World(SweepError::Blocked(_))
    ));
    assert_eq!(work.actors, before.actors);
    assert_eq!(actors.count(), 0);
    assert_eq!(actors.change_revision(), 0);
    assert_eq!(failure.actor.position, POSITION);
    assert_eq!(session.step(), 1);
    Ok(())
}
