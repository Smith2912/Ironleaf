//! Original terminal-epoch fixtures in owned roots; no game data or authentication.
//! Encoded seed input does not attest a previous shutdown; load uses a fresh barrier.
use ironleaf_integration::{
    actors::ActorLimits,
    bindings::{BindingLimits, Bindings, HostPlayerKey},
    edit_owner::PreparedCheckpoint,
    playable_owner::{PlayableOwner, PlayableOwnerError},
};
use ironleaf_model::{BlockPos, BlockState, ChunkPos};
use ironleaf_sim::BlockCommand;
use ironleaf_storage::{
    RecordLimits,
    actors::{ActorRecord, ActorRecordLimits, StoredActor, StoredStack},
    host::{Durability, HostStore, playable::PlayableHostError},
    playable::{IdentityEntry, PlayableLimits, PlayableRecord, encode_playable_record},
};
use ironleaf_world::{ChunkSnapshot, snapshot::SnapshotLimits};
use std::{
    fs,
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
};

const WORLD: [u8; 16] = [21; 16];
const KEY: HostPlayerKey = HostPlayerKey([22; 16]);
const POSITION: BlockPos = BlockPos { x: 0, y: 0, z: 0 };
const ACTORS: ActorLimits = ActorLimits {
    maximum_actors: 1,
    maximum_inventory_slots: 2,
    maximum_stack_count: 10,
};
const LIMITS: PlayableLimits = PlayableLimits {
    maximum_bytes: 512,
    maximum_identities: 1,
    world: SnapshotLimits {
        maximum_bytes: 128,
        maximum_entries: 4,
    },
    actors: ActorRecordLimits {
        maximum_bytes: 128,
        maximum_actors: 1,
        maximum_slots_per_actor: 2,
        maximum_total_slots: 2,
    },
};
static NEXT: AtomicU64 = AtomicU64::new(1);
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
            let id = NEXT
                .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |id| id.checked_add(1))
                .map_err(show)?;
            let path = parent.join(format!(
                "ironleaf-terminal-epoch-{}-{id}",
                std::process::id()
            ));
            match fs::create_dir(&path) {
                Ok(()) => return Ok(Self { path, parent }),
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => continue,
                Err(error) => return Err(show(error)),
            }
        }
        Err("owned root acquisition exhausted".into())
    }
    fn store(&self) -> Result<HostStore, String> {
        HostStore::open(
            &self.path,
            RecordLimits {
                maximum_bytes: 512,
                maximum_entries: 4,
            },
        )
        .map_err(show)
    }
    fn seed(&self, generation: u64) -> Result<(), String> {
        let record = PlayableRecord {
            world_id: WORLD,
            world: ChunkSnapshot {
                position: ChunkPos { x: 0, z: 0 },
                default_state: BlockState(0),
                entries: vec![],
            },
            actors: ActorRecord {
                entries: vec![StoredActor {
                    slot: 0,
                    revision: 4,
                    position: POSITION,
                    maximum_stack_count: 10,
                    inventory: vec![
                        Some(StoredStack {
                            item: 43,
                            count: 2,
                            wear: None,
                        }),
                        None,
                    ],
                }],
            },
            identities: vec![IdentityEntry {
                key: KEY.0,
                slot: 0,
                revision: 4,
            }],
            resources: None,
            motions: Vec::new(),
        };
        let body = encode_playable_record(&record, LIMITS).map_err(show)?;
        assert!(body.len() <= 512);
        let mut bytes = b"ILPF\x01".to_vec();
        bytes.extend_from_slice(&generation.to_be_bytes());
        bytes.extend_from_slice(&body);
        fs::write(self.path.join("playable.ilpf"), bytes).map_err(show)
    }
    fn bytes(&self) -> Result<Vec<u8>, String> {
        fs::read(self.path.join("playable.ilpf")).map_err(show)
    }
    fn no_temp(&self) {
        assert!(!self.path.join("playable.ilpf.tmp").exists());
    }
}
impl Drop for Root {
    fn drop(&mut self) {
        if let Ok(path) = fs::canonicalize(&self.path) {
            if path.parent() == Some(self.parent.as_path())
                && path.file_name().is_some_and(|name| {
                    name.to_string_lossy()
                        .starts_with("ironleaf-terminal-epoch-")
                })
            {
                let _ = fs::remove_dir_all(path);
            }
        }
    }
}
fn load(root: &Root, generation: u64) -> Result<Option<PlayableOwner>, String> {
    match PlayableOwner::load(root.store()?, WORLD, generation, LIMITS, ACTORS) {
        Ok(owner) => Ok(Some(owner)),
        Err(PlayableOwnerError::Host(PlayableHostError::DirectoryUnconfirmed)) => Ok(None),
        Err(error) => Err(show(error)),
    }
}

#[derive(Debug, PartialEq, Eq)]
struct Observed {
    world: PreparedCheckpoint,
    world_dirty: bool,
    generation: Option<u64>,
    confirmed: bool,
    frozen: bool,
    actor_change_revision: u64,
    actor_count: usize,
    actor_slots: usize,
    actor_generation: Option<u64>,
    actor_dirty: bool,
    actor_position: BlockPos,
    actor_revision: u64,
    maximum_stack: u32,
    inventory: Vec<Option<(u32, u32)>>,
}
fn observe(owner: &PlayableOwner) -> Result<Observed, String> {
    let actors = owner.actors();
    let handle = actors.handle_at_slot(0).ok_or("missing actor")?;
    let view = actors.view(handle).map_err(show)?;
    Ok(Observed {
        world: owner.editor().prepare_checkpoint().map_err(show)?,
        world_dirty: owner.editor().is_dirty(),
        generation: owner.generation(),
        confirmed: owner.is_confirmed(),
        frozen: owner.is_frozen(),
        actor_change_revision: actors.change_revision(),
        actor_count: actors.count(),
        actor_slots: actors.slot_count(),
        actor_generation: actors.persisted_generation(),
        actor_dirty: actors.is_dirty(),
        actor_position: view.position,
        actor_revision: view.revision,
        maximum_stack: view.inventory.max_count(),
        inventory: view
            .inventory
            .slots()
            .iter()
            .map(|stack| stack.map(|stack| (stack.item().0, stack.count())))
            .collect(),
    })
}
fn reject_unchanged(
    owner: &mut PlayableOwner,
    root: &Root,
    operation: impl FnOnce(&mut PlayableOwner) -> Result<(), PlayableOwnerError>,
) -> Result<(), String> {
    let before = observe(owner)?;
    let bytes = root.bytes()?;
    assert!(matches!(
        operation(owner),
        Err(PlayableOwnerError::GenerationOverflow)
    ));
    assert_eq!(observe(owner)?, before);
    assert_eq!(root.bytes()?, bytes);
    root.no_temp();
    Ok(())
}
fn terminal_refusals(owner: &mut PlayableOwner, root: &Root) -> Result<(), String> {
    assert_eq!(owner.generation(), Some(u64::MAX));
    assert!(owner.is_confirmed());
    assert!(!owner.is_frozen());
    let handle = owner.actors().handle_at_slot(0).ok_or("missing actor")?;
    let view = owner.actors().view(handle).map_err(show)?;
    let revision = view.revision;
    let position = view.position;
    let actual = owner.editor().block(POSITION).map_err(show)?;
    let replacement = if actual == BlockState(0) {
        BlockState(1)
    } else {
        BlockState(0)
    };
    reject_unchanged(owner, root, |owner| {
        owner
            .edit(BlockCommand {
                position: POSITION,
                expected: actual,
                replacement,
            })
            .map(|_| ())
    })?;
    reject_unchanged(owner, root, |owner| {
        owner
            .position(
                handle,
                revision,
                position,
                BlockPos {
                    x: position.x + 1,
                    ..position
                },
            )
            .map(|_| ())
    })?;
    reject_unchanged(owner, root, |owner| {
        owner.transfer(handle, revision, 0, 1, 1).map(|_| ())
    })?;
    reject_unchanged(owner, root, |owner| owner.checkpoint().map(|_| ()))?;
    // A terminal confirmed snapshot remains readable and can grant a fresh
    // binding under the same existing trusted-host assertion contract.
    let before = observe(owner)?;
    let mut bindings = Bindings::new(BindingLimits {
        maximum_bindings: 1,
    })
    .map_err(show)?;
    let token = owner
        .reconnect(KEY, u64::MAX, revision, &mut bindings)
        .map_err(show)?;
    assert_eq!(bindings.lookup(KEY), Some(token));
    assert_eq!(observe(owner)?, before);
    assert_eq!(owner.actors().count(), 1);
    assert_eq!(owner.actors().slot_count(), 1);
    Ok(())
}

#[test]
fn terminal_epoch_load_refuses_all_mutation_and_keeps_confirmed_snapshot_readable()
-> Result<(), String> {
    let root = Root::new()?;
    root.seed(u64::MAX)?;
    let Some(mut owner) = load(&root, u64::MAX)? else {
        return Ok(());
    };
    assert_eq!(owner.editor().persisted_generation(), Some(u64::MAX));
    assert_eq!(owner.editor().revision(), 0);
    assert_eq!(owner.actors().persisted_generation(), Some(u64::MAX));
    assert_eq!(owner.editor().block(POSITION).map_err(show)?, BlockState(0));
    let before = observe(&owner)?;
    assert_eq!(before.actor_revision, 4);
    assert_eq!(before.inventory, [Some((43, 2)), None]);
    terminal_refusals(&mut owner, &root)?;
    assert_eq!(observe(&owner)?, before);
    println!("Terminal epoch confirmed load and unchanged mutation refusals completed");
    Ok(())
}

#[test]
fn penultimate_epoch_can_publish_final_save_then_reload_readonly_terminal_state()
-> Result<(), String> {
    let root = Root::new()?;
    root.seed(u64::MAX - 1)?;
    let Some(mut owner) = load(&root, u64::MAX - 1)? else {
        return Ok(());
    };
    let handle = owner.actors().handle_at_slot(0).ok_or("missing actor")?;
    owner
        .edit(BlockCommand {
            position: POSITION,
            expected: BlockState(0),
            replacement: BlockState(1),
        })
        .map_err(show)?;
    owner
        .position(handle, 4, POSITION, BlockPos { x: 1, ..POSITION })
        .map_err(show)?;
    owner.transfer(handle, 5, 0, 1, 1).map_err(show)?;
    assert!(!owner.is_confirmed());
    let receipt = owner.checkpoint().map_err(show)?;
    assert_eq!(receipt.generation(), u64::MAX);
    if receipt.durability() != Durability::FileAndDirectorySynced {
        assert!(owner.is_frozen() && !owner.is_confirmed());
        return Ok(());
    }
    assert_eq!(owner.editor().persisted_generation(), Some(u64::MAX));
    assert_eq!(owner.actors().persisted_generation(), Some(u64::MAX));
    let saved = observe(&owner)?;
    assert_eq!(saved.world.revision(), 1);
    assert_eq!(saved.actor_revision, 6);
    assert_eq!(saved.inventory, [Some((43, 1)), Some((43, 1))]);
    assert_eq!(saved.actor_position, BlockPos { x: 1, ..POSITION });
    terminal_refusals(&mut owner, &root)?;
    let bytes = root.bytes()?;
    drop(owner);
    let Some(mut owner) = load(&root, u64::MAX)? else {
        return Ok(());
    };
    let reloaded = observe(&owner)?;
    assert_eq!(reloaded.world.snapshot(), saved.world.snapshot());
    assert_eq!(reloaded.world.revision(), 0);
    assert_eq!(reloaded.actor_revision, saved.actor_revision);
    assert_eq!(reloaded.actor_position, saved.actor_position);
    assert_eq!(reloaded.inventory, saved.inventory);
    assert_eq!(reloaded.maximum_stack, 10);
    assert_eq!(reloaded.actor_change_revision, 0);
    assert_eq!(reloaded.actor_generation, Some(u64::MAX));
    terminal_refusals(&mut owner, &root)?;
    assert_eq!(root.bytes()?, bytes);
    println!("Terminal epoch final publication and confirmed reload completed");
    Ok(())
}

#[cfg(unix)]
#[test]
fn unsupported_saved_motion_keeps_exact_record_and_reconciliation_fence() -> Result<(), String> {
    use ironleaf_storage::playable::{MotionEntry, decode_playable_record};
    let root = Root::new()?;
    root.seed(1)?;
    let legacy = root.bytes()?;
    let mut record = decode_playable_record(&legacy[13..], LIMITS).map_err(show)?;
    record.motions.push(MotionEntry {
        slot: 0,
        revision: 4,
        position_bits: [0.5f64.to_bits(); 3],
        vertical_velocity_bits: (-0.25f64).to_bits(),
        jump_delay: 0,
        flags: 0x1e,
    });
    let mut expected = legacy[..13].to_vec();
    expected.extend_from_slice(&encode_playable_record(&record, LIMITS).map_err(show)?);
    fs::write(root.path.join("playable.ilpf"), &expected).map_err(show)?;
    assert!(matches!(
        PlayableOwner::load(root.store()?, WORLD, 1, LIMITS, ACTORS),
        Err(PlayableOwnerError::UnsupportedMotion)
    ));
    assert_eq!(root.bytes()?, expected);
    assert!(root.path.join(".ironleaf-writer.lock").is_file());
    assert!(root.store().is_err());
    root.no_temp();
    Ok(())
}
