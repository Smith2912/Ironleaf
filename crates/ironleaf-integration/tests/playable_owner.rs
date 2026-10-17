use ironleaf_integration::{
    actors::{ActorLimits, ActorState, Actors},
    bindings::{BindingLimits, Bindings, HostPlayerKey},
    edit_owner::ChunkEditor,
    playable_owner::{PlayableAdmission, PlayableOwner, PlayableOwnerError},
};
use ironleaf_model::{BlockPos, BlockState, ChunkPos};
use ironleaf_sim::{
    BlockCommand,
    inventory::{Inventory, ItemId, Stack},
};
use ironleaf_storage::{
    RecordLimits,
    actors::ActorRecordLimits,
    host::{Durability, HostStore},
    playable::PlayableLimits,
};
use ironleaf_world::{ChunkSnapshot, snapshot::SnapshotLimits};
use std::{
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
};
static NEXT: AtomicU64 = AtomicU64::new(0);
const WORLD: [u8; 16] = [9; 16];
const KEY: HostPlayerKey = HostPlayerKey([7; 16]);
const ACTORS: ActorLimits = ActorLimits {
    maximum_actors: 2,
    maximum_inventory_slots: 2,
    maximum_stack_count: 10,
};
const LIMITS: PlayableLimits = PlayableLimits {
    maximum_bytes: 1024,
    maximum_identities: 2,
    world: SnapshotLimits {
        maximum_entries: 4,
        maximum_bytes: 128,
    },
    actors: ActorRecordLimits {
        maximum_bytes: 256,
        maximum_actors: 2,
        maximum_slots_per_actor: 2,
        maximum_total_slots: 4,
    },
};
fn show(error: impl std::fmt::Debug) -> String {
    format!("{error:?}")
}
struct Root(PathBuf);
impl Root {
    fn new() -> Result<Self, String> {
        let base = std::fs::canonicalize(std::env::temp_dir()).map_err(show)?;
        let path = base.join(format!(
            "playable-owner-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir(&path).map_err(show)?;
        Ok(Self(path))
    }
    fn store(&self) -> Result<HostStore, String> {
        HostStore::open(
            &self.0,
            RecordLimits {
                maximum_bytes: 1024,
                maximum_entries: 4,
            },
        )
        .map_err(show)
    }
}
impl Drop for Root {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}
fn admission(root: &Root) -> Result<PlayableAdmission, String> {
    let editor = ChunkEditor::new(
        ChunkSnapshot {
            position: ChunkPos { x: 0, z: 0 },
            default_state: BlockState(0),
            entries: vec![],
        },
        4,
    )
    .map_err(show)?;
    let mut actors = Actors::new(ACTORS).map_err(show)?;
    let mut inventory = Inventory::new(2, 2, 10).map_err(show)?;
    inventory
        .set_slot(0, Some(Stack::new(ItemId(5), 3).map_err(show)?))
        .map_err(show)?;
    let handle = actors
        .admit(ActorState {
            position: BlockPos { x: 0, y: 2, z: 0 },
            inventory,
        })
        .map_err(show)?;
    Ok(PlayableAdmission {
        store: root.store()?,
        editor,
        actors,
        associations: vec![(KEY, handle)],
    })
}
fn bindings() -> Result<Bindings, String> {
    Bindings::new(BindingLimits {
        maximum_bindings: 2,
    })
    .map_err(show)
}

#[test]
fn real_combined_save_reload_fresh_grants_world_inventory_and_revision() -> Result<(), String> {
    let root = Root::new()?;
    let incoming = admission(&root)?;
    let old = incoming.associations[0].1;
    let mut owner = PlayableOwner::create(incoming, WORLD, LIMITS).map_err(show)?;
    assert!(matches!(
        owner.reconnect(KEY, 1, 0, &mut bindings()?),
        Err(PlayableOwnerError::Unconfirmed)
    ));
    owner
        .edit(BlockCommand {
            position: BlockPos { x: 1, y: 2, z: 1 },
            expected: BlockState(0),
            replacement: BlockState(6),
        })
        .map_err(show)?;
    owner.transfer(old, 0, 0, 1, 1).map_err(show)?;
    owner
        .position(
            old,
            1,
            BlockPos { x: 0, y: 2, z: 0 },
            BlockPos { x: 2, y: 3, z: 2 },
        )
        .map_err(show)?;
    let receipt = owner.checkpoint().map_err(show)?;
    assert_eq!(receipt.generation(), 1);
    assert_eq!(owner.editor().persisted_generation(), Some(1));
    assert_eq!(owner.actors().persisted_generation(), Some(1));
    if receipt.durability() != Durability::FileAndDirectorySynced {
        assert!(!owner.is_confirmed());
        return Ok(());
    }
    assert!(owner.is_confirmed());
    let mut grants = bindings()?;
    assert!(matches!(
        owner.reconnect(KEY, 2, 2, &mut grants),
        Err(PlayableOwnerError::GenerationMismatch)
    ));
    assert!(matches!(
        owner.reconnect(KEY, 1, 1, &mut grants),
        Err(PlayableOwnerError::RevisionMismatch)
    ));
    let token = owner.reconnect(KEY, 1, 2, &mut grants).map_err(show)?;
    assert_eq!(grants.resolve(token, owner.actors()).map_err(show)?, old);
    grants.revoke(token).map_err(show)?;
    drop(owner);
    let mut restored =
        PlayableOwner::load(root.store()?, WORLD, 1, LIMITS, ACTORS).map_err(show)?;
    let fresh = restored.actors().handle_at_slot(0).ok_or("fresh handle")?;
    assert_ne!(old, fresh);
    assert!(restored.actors().view(old).is_err());
    assert_eq!(
        restored
            .editor()
            .block(BlockPos { x: 1, y: 2, z: 1 })
            .map_err(show)?,
        BlockState(6)
    );
    let view = restored.actors().view(fresh).map_err(show)?;
    assert_eq!(
        (view.position, view.revision),
        (BlockPos { x: 2, y: 3, z: 2 }, 2)
    );
    assert_eq!(view.inventory.slots()[0].ok_or("stack")?.count(), 2);
    assert_eq!(view.inventory.slots()[1].ok_or("stack")?.count(), 1);
    assert!(restored.reconnect(KEY, 1, 2, &mut grants).is_ok());
    assert!(matches!(
        restored.position(fresh, 2, view_position(), BlockPos { x: 16, y: 3, z: 2 }),
        Err(PlayableOwnerError::WrongChunk)
    ));
    restored
        .position(fresh, 2, view_position(), BlockPos { x: 3, y: 3, z: 2 })
        .map_err(show)?;
    assert!(matches!(
        restored.reconnect(HostPlayerKey([8; 16]), 1, 3, &mut bindings()?),
        Err(PlayableOwnerError::Unconfirmed)
    ));
    assert_eq!(restored.checkpoint().map_err(show)?.generation(), 2);
    Ok(())
}
fn view_position() -> BlockPos {
    BlockPos { x: 2, y: 3, z: 2 }
}

#[test]
fn admission_failure_returns_custody_and_no_file_then_bounds_preserve_live_state()
-> Result<(), String> {
    let root = Root::new()?;
    let mut incoming = admission(&root)?;
    incoming.associations.clear();
    let rejected = PlayableOwner::create(incoming, WORLD, LIMITS)
        .err()
        .ok_or("rejected incomplete")?;
    assert!(matches!(
        rejected.error,
        PlayableOwnerError::IncompleteAssociations
    ));
    assert_eq!(rejected.incoming.actors.count(), 1);
    assert!(!root.0.join("playable.ilpf").exists());
    let mut incoming = rejected.incoming;
    let handle = incoming.actors.handle_at_slot(0).ok_or("handle")?;
    incoming.associations.push((KEY, handle));
    let mut owner = PlayableOwner::create(
        incoming,
        WORLD,
        PlayableLimits {
            world: SnapshotLimits {
                maximum_entries: 0,
                ..LIMITS.world
            },
            ..LIMITS
        },
    )
    .map_err(show)?;
    assert!(
        owner
            .edit(BlockCommand {
                position: BlockPos { x: 0, y: 0, z: 0 },
                expected: BlockState(0),
                replacement: BlockState(1)
            })
            .is_err()
    );
    assert_eq!(owner.editor().revision(), 0);
    assert_eq!(
        owner
            .editor()
            .block(BlockPos { x: 0, y: 0, z: 0 })
            .map_err(show)?,
        BlockState(0)
    );
    assert_eq!(owner.generation(), None);
    Ok(())
}

#[test]
fn namespace_epoch_partial_temp_and_stale_target_fail_closed() -> Result<(), String> {
    let root = Root::new()?;
    let mut owner = PlayableOwner::create(admission(&root)?, WORLD, LIMITS).map_err(show)?;
    let receipt = owner.checkpoint().map_err(show)?;
    if receipt.durability() != Durability::FileAndDirectorySynced {
        return Ok(());
    }
    drop(owner);
    assert!(PlayableOwner::load(root.store()?, [8; 16], 1, LIMITS, ACTORS).is_err());
    assert!(PlayableOwner::load(root.store()?, WORLD, 2, LIMITS, ACTORS).is_err());
    let mut owner = PlayableOwner::load(root.store()?, WORLD, 1, LIMITS, ACTORS).map_err(show)?;
    let before = std::fs::read(root.0.join("playable.ilpf")).map_err(show)?;
    // Owned simulated competing/malformed target; same original filesystem only.
    std::fs::write(root.0.join("playable.ilpf"), b"partial").map_err(show)?;
    assert!(owner.checkpoint().is_err());
    assert!(owner.is_frozen());
    assert_eq!(owner.generation(), Some(1));
    assert!(matches!(
        owner.reconnect(KEY, 1, 0, &mut bindings()?),
        Err(PlayableOwnerError::Unconfirmed)
    ));
    assert!(matches!(
        owner.position(
            owner.actors().handle_at_slot(0).ok_or("handle")?,
            0,
            BlockPos { x: 0, y: 2, z: 0 },
            BlockPos { x: 1, y: 2, z: 0 }
        ),
        Err(PlayableOwnerError::Frozen)
    ));
    drop(owner);
    std::fs::write(root.0.join("playable.ilpf"), before).map_err(show)?;
    std::fs::write(root.0.join("playable.ilpf.tmp"), b"partial owned staging").map_err(show)?;
    assert!(PlayableOwner::load(root.store()?, WORLD, 1, LIMITS, ACTORS).is_err());
    Ok(())
}
