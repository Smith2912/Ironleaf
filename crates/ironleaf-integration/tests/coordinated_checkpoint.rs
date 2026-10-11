//! Prospective coordinated persistence scenarios; source compiled, never executed.
use ironleaf_integration::{
    actors::{ActorLimits, ActorState, Actors},
    coordinated_checkpoint::{
        CheckpointRecord, CheckpointStatus, commit_coordinated, prepare_coordinated,
    },
    session::{SessionLimits, WorldSession},
};
use ironleaf_model::{BlockPos, BlockState, ChunkPos};
use ironleaf_sim::inventory::Inventory;
use ironleaf_storage::{
    RecordLimits,
    actors::ActorRecordLimits,
    host::{Durability, HostStore},
};
use std::{
    fs, io,
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
};

const LEFT: ChunkPos = ChunkPos { x: -1, z: 0 };
const RIGHT: ChunkPos = ChunkPos { x: 0, z: 0 };
const CAPS: ActorRecordLimits = ActorRecordLimits {
    maximum_bytes: 4096,
    maximum_actors: 2,
    maximum_slots_per_actor: 2,
    maximum_total_slots: 4,
};
const ACTORS: ActorLimits = ActorLimits {
    maximum_actors: 2,
    maximum_inventory_slots: 2,
    maximum_stack_count: 16,
};
fn show(error: impl std::fmt::Debug) -> String {
    format!("{error:?}")
}
struct Root(PathBuf);
impl Root {
    fn new() -> Result<Self, String> {
        let base = fs::canonicalize(std::env::temp_dir()).map_err(show)?;
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(show)?
            .as_nanos();
        for attempt in 0..32 {
            let path = base.join(format!(
                "ironleaf-coordinated-m21-{}-{stamp}-{attempt}",
                std::process::id()
            ));
            match fs::create_dir(&path) {
                Ok(()) => return Ok(Self(path)),
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(error) => return Err(show(error)),
            }
        }
        Err("fixture root acquisition bound exhausted".into())
    }
    fn chunk(&self, p: ChunkPos) -> PathBuf {
        self.0.join(format!("chunk_{}_{}.ilcf", p.x, p.z))
    }
}
impl Drop for Root {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn owners(root: &Root) -> Result<(WorldSession, Actors), String> {
    let store = HostStore::open(
        &root.0,
        RecordLimits {
            maximum_bytes: 4096,
            maximum_entries: 8,
        },
    )
    .map_err(show)?;
    let mut session = WorldSession::new(
        store,
        SessionLimits {
            maximum_resident_chunks: 2,
            maximum_entries_per_chunk: 4,
            maximum_total_entries: 8,
            maximum_commands_per_step: 2,
        },
    )
    .map_err(show)?;
    session.create_empty(LEFT, BlockState(0)).map_err(show)?;
    session.create_empty(RIGHT, BlockState(0)).map_err(show)?;
    let mut actors = Actors::new(ACTORS).map_err(show)?;
    actors
        .admit(ActorState {
            position: BlockPos { x: 0, y: 1, z: 0 },
            inventory: Inventory::new(2, 2, 16).map_err(show)?,
        })
        .map_err(show)?;
    Ok((session, actors))
}

#[test]
fn ordered_receipts_restore_fresh_handles_and_directory_uncertainty() -> Result<(), String> {
    let root = Root::new()?;
    let (mut session, mut actors) = owners(&root)?;
    let old = actors.handle_at_slot(0).ok_or("missing actor")?;
    let prepared = prepare_coordinated(&session, &actors, CAPS).map_err(show)?;
    let report = commit_coordinated(&mut session, &mut actors, &prepared, CAPS).map_err(show)?;
    assert_eq!(
        report.records.iter().map(|r| r.record).collect::<Vec<_>>(),
        vec![
            CheckpointRecord::Chunk(LEFT),
            CheckpointRecord::Chunk(RIGHT),
            CheckpointRecord::Actors
        ]
    );
    assert!(report.all_records_visible_acknowledged());
    let actor_receipt = report.records[2]
        .visible_receipt()
        .ok_or("no actor receipt")?;
    assert_eq!(actors.persisted_generation(), Some(1));
    assert_eq!(
        actors.is_dirty(),
        actor_receipt.durability == Durability::DirectoryUnconfirmed
    );
    let stored = session
        .read_stored_actors(CAPS)
        .map_err(show)?
        .ok_or("missing stored record")?;
    let restored = Actors::from_stored(&stored, ACTORS, CAPS).map_err(show)?;
    assert!(restored.view(old).is_err());
    assert!(!restored.is_dirty());
    assert!(commit_coordinated(&mut session, &mut actors, &prepared, CAPS).is_err());
    Ok(())
}

#[test]
fn stale_actor_token_rejects_before_any_record_creation() -> Result<(), String> {
    let root = Root::new()?;
    let (mut session, mut actors) = owners(&root)?;
    let token = prepare_coordinated(&session, &actors, CAPS).map_err(show)?;
    let handle = actors.handle_at_slot(0).ok_or("missing actor")?;
    actors.retire(handle).map_err(show)?;
    assert!(commit_coordinated(&mut session, &mut actors, &token, CAPS).is_err());
    assert!(!root.chunk(LEFT).exists());
    assert!(!root.0.join("actors.ilaf").exists());
    Ok(())
}

#[test]
fn second_world_temp_blocks_later_records_and_preserves_partial_receipt() -> Result<(), String> {
    let root = Root::new()?;
    let (mut session, mut actors) = owners(&root)?;
    let temp = root.0.join("chunk_0_0.ilcf.tmp");
    fs::write(&temp, b"operator inspection bytes").map_err(show)?;
    let token = prepare_coordinated(&session, &actors, CAPS).map_err(show)?;
    let report = commit_coordinated(&mut session, &mut actors, &token, CAPS).map_err(show)?;
    assert!(report.records[0].visible_receipt().is_some());
    assert!(matches!(
        report.records[1].status,
        CheckpointStatus::Failed(_)
    ));
    assert!(matches!(
        report.records[2].status,
        CheckpointStatus::NotAttempted
    ));
    assert_eq!(fs::read(&temp).map_err(show)?, b"operator inspection bytes");
    assert!(!root.0.join("actors.ilaf").exists());
    assert!(actors.is_dirty());
    assert!(commit_coordinated(&mut session, &mut actors, &token, CAPS).is_err());
    Ok(())
}

#[test]
fn corrupted_actor_target_blocks_overwrite_after_acknowledged_world_records() -> Result<(), String>
{
    let root = Root::new()?;
    let (mut session, mut actors) = owners(&root)?;
    let target = root.0.join("actors.ilaf");
    fs::write(&target, b"corrupt original actor data").map_err(show)?;
    let token = prepare_coordinated(&session, &actors, CAPS).map_err(show)?;
    let report = commit_coordinated(&mut session, &mut actors, &token, CAPS).map_err(show)?;
    assert!(report.records[0].visible_receipt().is_some());
    assert!(report.records[1].visible_receipt().is_some());
    assert!(matches!(
        report.records[2].status,
        CheckpointStatus::Failed(_)
    ));
    assert!(!report.all_records_visible_acknowledged());
    assert_eq!(
        fs::read(target).map_err(show)?,
        b"corrupt original actor data"
    );
    assert!(session.read_stored_actors(CAPS).is_err());
    assert_eq!(actors.persisted_generation(), None);
    assert!(actors.is_dirty());
    Ok(())
}
