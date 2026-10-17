//! Original custody/catalog fixture source, never executed by this worker.
use ironleaf_integration::{actors::*, occupancy::*};
use ironleaf_model::BlockPos;
use ironleaf_sim::inventory::{Inventory, ItemId, Stack};

fn show(error: impl std::fmt::Debug) -> String {
    format!("{error:?}")
}
fn limits() -> ActorLimits {
    ActorLimits {
        maximum_actors: 2,
        maximum_inventory_slots: 2,
        maximum_stack_count: 10,
    }
}
fn incoming() -> Result<ActorState, String> {
    let mut inventory = Inventory::new(2, 2, 10).map_err(show)?;
    inventory
        .set_slot(0, Some(Stack::new(ItemId(19), 3).map_err(show)?))
        .map_err(show)?;
    Ok(ActorState {
        position: BlockPos { x: -1, y: 7, z: 0 },
        inventory,
    })
}
const BODY: BodyBox = BodyBox {
    min: [-128, 0, 0],
    max: [896, 1024, 1024],
};

#[test]
fn cancelled_or_dropped_admission_preserves_owner_and_recovers_inventory() -> Result<(), String> {
    let mut actors = Actors::new(limits()).map_err(show)?;
    let prepared = actors.prepare_admission(incoming()?).map_err(show)?;
    let predicted = prepared.handle();
    let recovered = prepared.cancel();
    assert_eq!(actors.count(), 0);
    assert_eq!(actors.change_revision(), 0);
    assert_eq!(
        actors.view(predicted).err(),
        Some(ActorError::InvalidHandle)
    );
    assert_eq!(
        recovered.inventory.slots()[0],
        Some(Stack::new(ItemId(19), 3).map_err(show)?)
    );
    {
        let candidate = actors.prepare_admission(incoming()?).map_err(show)?;
        assert_eq!(candidate.handle(), predicted);
    }
    assert_eq!(actors.count(), 0);
    assert_eq!(actors.change_revision(), 0);
    let committed = actors.prepare_admission(recovered).map_err(show)?.commit();
    assert_eq!(committed, predicted);
    assert_eq!((actors.count(), actors.change_revision()), (1, 1));
    let view = actors.view(committed).map_err(show)?;
    assert_eq!(
        (view.position, view.revision),
        (BlockPos { x: -1, y: 7, z: 0 }, 0)
    );
    assert_eq!(
        view.inventory.slots()[0],
        Some(Stack::new(ItemId(19), 3).map_err(show)?)
    );
    Ok(())
}

#[test]
fn admission_capacity_and_inventory_refusals_return_complete_incoming_state() -> Result<(), String>
{
    let mut actors = Actors::new(ActorLimits {
        maximum_actors: 0,
        ..limits()
    })
    .map_err(show)?;
    let error = match actors.prepare_admission(incoming()?) {
        Err(error) => error,
        Ok(_) => return Err("expected capacity".into()),
    };
    assert_eq!(error.error, ActorError::Capacity);
    assert_eq!(error.actor.position, BlockPos { x: -1, y: 7, z: 0 });
    assert_eq!(
        error.actor.inventory.slots()[0],
        Some(Stack::new(ItemId(19), 3).map_err(show)?)
    );
    assert_eq!(actors.change_revision(), 0);
    let mut actors = Actors::new(ActorLimits {
        maximum_inventory_slots: 1,
        ..limits()
    })
    .map_err(show)?;
    let error = match actors.prepare_admission(error.actor) {
        Err(error) => error,
        Ok(_) => return Err("expected inventory capacity".into()),
    };
    assert_eq!(error.error, ActorError::InventoryCapacity);
    assert_eq!(error.actor.inventory.slots().len(), 2);
    assert_eq!((actors.count(), actors.change_revision()), (0, 0));
    Ok(())
}

#[test]
fn body_addition_stages_owned_copy_and_keeps_original_configured_limits() -> Result<(), String> {
    let mut actors = Actors::new(limits()).map_err(show)?;
    let a = actors.admit(incoming()?).map_err(show)?;
    let b = actors.prepare_admission(incoming()?).map_err(show)?;
    let predicted = b.handle();
    let original = BodyCatalog::new(
        &[BodyEntry {
            handle: a,
            boxes: &[BODY],
        }],
        BodyCatalogLimits {
            maximum_entries: 2,
            maximum_boxes_per_actor: 1,
        },
    )
    .map_err(show)?;
    let mut source = [BODY];
    let added = original.with_added_body(predicted, &source).map_err(show)?;
    source[0].max = [1, 1, 1];
    assert_ne!(source[0], BODY);
    assert_eq!(original.boxes(predicted), None);
    assert_eq!(original.boxes(a), Some([BODY].as_slice()));
    assert_eq!(added.boxes(a), Some([BODY].as_slice()));
    assert_eq!(added.boxes(predicted), Some([BODY].as_slice()));
    assert_eq!(added.max_boxes_per_actor(), 1);
    assert_eq!(
        added.with_added_body(a, &[]).err(),
        Some(BodyCatalogError::DuplicateActor)
    );
    let recovered = b.cancel();
    assert_eq!(actors.count(), 1);
    let committed = actors.admit(recovered).map_err(show)?;
    assert_eq!(committed, predicted);
    let mut other = Actors::new(limits()).map_err(show)?;
    let c = other.admit(incoming()?).map_err(show)?;
    assert_eq!(
        added.with_added_body(c, &[]).err(),
        Some(BodyCatalogError::EntryLimit)
    );
    Ok(())
}

#[test]
fn malformed_or_oversized_body_addition_preserves_mapping_and_actor_guard() -> Result<(), String> {
    let mut actors = Actors::new(limits()).map_err(show)?;
    let prepared = actors.prepare_admission(incoming()?).map_err(show)?;
    let handle = prepared.handle();
    let original = BodyCatalog::new(
        &[],
        BodyCatalogLimits {
            maximum_entries: 1,
            maximum_boxes_per_actor: 1,
        },
    )
    .map_err(show)?;
    assert_eq!(
        original.with_added_body(handle, &[BODY, BODY]).err(),
        Some(BodyCatalogError::BoxLimit)
    );
    for bad in [
        BodyBox {
            min: [0; 3],
            max: [0; 3],
        },
        BodyBox {
            min: [-65537, 0, 0],
            max: [1; 3],
        },
        BodyBox {
            min: [0; 3],
            max: [65537, 1, 1],
        },
    ] {
        assert_eq!(
            original.with_added_body(handle, &[bad]).err(),
            Some(BodyCatalogError::InvalidBox)
        );
    }
    assert_eq!(original.boxes(handle), None);
    assert_eq!(original.max_boxes_per_actor(), 0);
    let recovered = prepared.cancel();
    assert_eq!((actors.count(), actors.change_revision()), (0, 0));
    let prepared = actors.prepare_admission(recovered).map_err(show)?;
    let empty = original
        .with_added_body(prepared.handle(), &[])
        .map_err(show)?;
    let committed = prepared.commit();
    assert_eq!(empty.boxes(committed), Some([].as_slice()));
    assert_eq!((actors.count(), actors.change_revision()), (1, 1));
    Ok(())
}
