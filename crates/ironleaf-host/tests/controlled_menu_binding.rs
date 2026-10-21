//! Inactive metadata tests. Publication expectations are not client-click replay
//! decisions; existing gameplay click history and actual owner custody stay separate.
use ironleaf_host::{
    controlled_menu_binding::{ControlledMenuBinding, MenuBindingError as E, MenuBindingLimits},
    survival_projection::{ControlledMenuKind as Kind, FiniteSurvivalBindings},
};
use ironleaf_integration::{
    actors::ActorState,
    edit_owner::ChunkEditor,
    flat_initialization::FlatContext,
    fractional_survival::{ControlledMenuContext, ControlledSurvivalConfig, FractionalSurvival},
    section_projection::StateMapping,
    survival_resources::SurvivalResourceProfile,
};
use ironleaf_java::gameplay_inventory::{InventoryLimits, decode_container_content};
use ironleaf_model::{BlockPos, BlockState, ChunkPos};
use ironleaf_sim::{
    crafting::{RecipeRules, SurvivalItems},
    inventory::{Inventory, ItemId},
};
use ironleaf_world::{ChunkSnapshot, LocalBlockPos};
fn binding() -> Result<ControlledMenuBinding, E> {
    ControlledMenuBinding::new(MenuBindingLimits::default())
}

#[test]
fn foreign_stale_and_closed_expectations_cannot_change_metadata() -> Result<(), E> {
    let mut a = binding()?;
    let mut b = binding()?;
    let a0 = a.current()?;
    let b0 = b.current()?;
    assert_eq!(
        (a0.container_id(), a0.state_id(), a0.kind()),
        (0, 0, Kind::Player)
    );
    assert_eq!(
        (b0.container_id(), b0.state_id(), b0.kind()),
        (0, 0, Kind::Player)
    );
    assert_ne!(a0.identity(), b0.identity());
    assert_eq!(a.check_publication(b0), Err(E::WrongConnection));
    assert!(matches!(a.prepare_publication(b0), Err(E::WrongConnection)));
    assert!(matches!(a.prepare_open_table(b0), Err(E::WrongConnection)));
    assert_eq!(a.current()?, a0);
    assert_eq!(b.current()?, b0);
    let a1 = a.prepare_publication(a0)?.commit();
    assert_eq!(a.check_publication(a0), Err(E::StalePublication));
    assert!(matches!(
        a.prepare_publication(a0),
        Err(E::StalePublication)
    ));
    assert_eq!(a.current()?, a1);
    a.close_connection();
    a.close_connection();
    assert_eq!(a.current(), Err(E::Closed));
    assert_eq!(a.check_publication(a1), Err(E::Closed));
    assert!(matches!(a.prepare_publication(a1), Err(E::Closed)));
    assert!(matches!(a.prepare_open_table(a1), Err(E::Closed)));
    assert!(matches!(a.prepare_close_table(a1), Err(E::Closed)));
    assert_eq!(b.check_publication(a1), Err(E::WrongConnection));
    assert_eq!(b.current()?, b0);
    b.close_connection();
    Ok(())
}
#[test]
fn discarded_publication_retries_identically_and_consuming_commit_advances_once() -> Result<(), E> {
    let mut owner = binding()?;
    let before = owner.current()?;
    let future;
    {
        let pending = owner.prepare_publication(before)?;
        future = pending.publication();
        assert_eq!(future.identity(), before.identity());
        assert_eq!((future.container_id(), future.state_id()), (0, 1));
        drop(pending);
    }
    assert_eq!(owner.current()?, before);
    assert_eq!(owner.check_publication(future), Err(E::StalePublication));
    for _ in 0..4 {
        let pending = owner.prepare_publication(before)?;
        assert_eq!(pending.publication(), future);
        drop(pending);
        assert_eq!(owner.current()?, before);
    }
    let pending = owner.prepare_publication(before)?;
    assert_eq!(pending.publication(), future);
    // commit consumes the guard; it cannot be called twice through this API.
    assert_eq!(pending.commit(), future);
    assert_eq!(owner.current()?, future);
    assert!(matches!(
        owner.prepare_publication(before),
        Err(E::StalePublication)
    ));
    assert_eq!(owner.current()?, future);
    let next = owner.prepare_publication(future)?.commit();
    assert_eq!(next.state_id(), 2);
    assert_eq!(next.identity(), before.identity());
    Ok(())
}
#[test]
fn table_lifecycle_fences_previous_player_zero_and_never_reuses_closed_table() -> Result<(), E> {
    let mut owner = binding()?;
    let player0 = owner.current()?;
    assert!(matches!(
        owner.prepare_close_table(player0),
        Err(E::MenuKind)
    ));
    let proposed;
    {
        let pending = owner.prepare_open_table(player0)?;
        proposed = pending.publication();
        assert_eq!(
            (
                proposed.container_id(),
                proposed.state_id(),
                proposed.kind()
            ),
            (1, 1, Kind::Table)
        );
        drop(pending);
    }
    assert_eq!(owner.current()?, player0);
    assert_eq!(owner.check_publication(proposed), Err(E::StaleIdentity));
    let pending = owner.prepare_open_table(player0)?;
    assert_eq!(pending.publication(), proposed);
    let table1 = pending.commit();
    assert_eq!(owner.check_publication(player0), Err(E::StaleIdentity));
    assert!(matches!(owner.prepare_open_table(table1), Err(E::MenuKind)));
    let proposed_player;
    {
        let pending = owner.prepare_close_table(table1)?;
        proposed_player = pending.publication();
        assert_eq!(
            (
                proposed_player.container_id(),
                proposed_player.state_id(),
                proposed_player.kind()
            ),
            (0, 2, Kind::Player)
        );
        assert_ne!(proposed_player.identity(), player0.identity());
        drop(pending);
    }
    assert_eq!(owner.current()?, table1);
    let pending = owner.prepare_close_table(table1)?;
    assert_eq!(pending.publication(), proposed_player);
    let player2 = pending.commit();
    assert_eq!(owner.check_publication(table1), Err(E::StaleIdentity));
    assert_eq!(owner.check_publication(player0), Err(E::StaleIdentity));
    let table2 = owner.prepare_open_table(player2)?.commit();
    assert_eq!(
        (table2.container_id(), table2.state_id(), table2.kind()),
        (2, 3, Kind::Table)
    );
    assert_ne!(table2.identity(), table1.identity());
    assert_eq!(owner.check_publication(table1), Err(E::StaleIdentity));
    Ok(())
}
#[test]
fn configured_exhaustion_preserves_state_and_terminal_teardown_remains_possible() -> Result<(), E> {
    for limits in [
        MenuBindingLimits {
            maximum_table_id: -1,
            ..Default::default()
        },
        MenuBindingLimits {
            maximum_state_id: -1,
            ..Default::default()
        },
        MenuBindingLimits {
            maximum_state_id: 32768,
            ..Default::default()
        },
    ] {
        assert!(matches!(
            ControlledMenuBinding::new(limits),
            Err(E::InvalidLimits)
        ));
    }
    let mut owner = ControlledMenuBinding::new(MenuBindingLimits {
        maximum_table_id: 1,
        ..Default::default()
    })?;
    let initial = owner.current()?;
    let table = owner.prepare_open_table(initial)?.commit();
    let player = owner.prepare_close_table(table)?.commit();
    assert!(matches!(
        owner.prepare_open_table(player),
        Err(E::ContainerOverflow)
    ));
    assert_eq!(owner.current()?, player);
    let same_menu = owner.prepare_publication(player)?.commit();
    assert_eq!(same_menu.state_id(), 3); // Failed open consumed no publication credit.
    let mut owner = ControlledMenuBinding::new(MenuBindingLimits {
        maximum_state_id: 1,
        ..Default::default()
    })?;
    let before = owner.current()?;
    let last = owner.prepare_publication(before)?.commit();
    assert!(matches!(
        owner.prepare_publication(last),
        Err(E::StateOverflow)
    ));
    assert!(matches!(
        owner.prepare_open_table(last),
        Err(E::StateOverflow)
    ));
    assert_eq!(owner.current()?, last);
    owner.close_connection();
    assert_eq!(owner.current(), Err(E::Closed));
    let mut owner = ControlledMenuBinding::new(MenuBindingLimits {
        maximum_lifecycle: 1,
        ..Default::default()
    })?;
    let before = owner.current()?;
    let table = owner.prepare_open_table(before)?.commit();
    assert!(matches!(
        owner.prepare_close_table(table),
        Err(E::LifecycleOverflow)
    ));
    assert_eq!(owner.current()?, table);
    let next = owner.prepare_publication(table)?.commit();
    assert_eq!(next.state_id(), 2);
    owner.close_connection();
    assert_eq!(owner.current(), Err(E::Closed));
    Ok(())
}
#[test]
fn actual_state_boundary_refuses_wrap_instead_of_reauthorizing_state_zero() -> Result<(), E> {
    let mut owner = binding()?;
    let initial = owner.current()?;
    let mut current = initial;
    for state in 1..=32767 {
        current = owner.prepare_publication(current)?.commit();
        assert_eq!(current.state_id(), state);
    }
    assert_eq!(current.state_id(), 32767);
    assert_eq!(current.identity(), initial.identity());
    assert!(matches!(
        owner.prepare_publication(current),
        Err(E::StateOverflow)
    ));
    assert_eq!(owner.current()?, current);
    assert_eq!(owner.check_publication(initial), Err(E::StalePublication));
    owner.close_connection();
    assert_eq!(owner.current(), Err(E::Closed));
    Ok(())
}
fn show(e: impl core::fmt::Debug) -> String {
    format!("{e:?}")
}
fn fixture() -> Result<(FractionalSurvival, FiniteSurvivalBindings), String> {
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
    entries.push((LocalBlockPos { x: 8, y: 1, z: 9 }, BlockState(14)));
    entries.sort_by_key(|v| (v.0.x, v.0.y, v.0.z));
    let editor = ChunkEditor::new(
        ChunkSnapshot {
            position: ChunkPos { x: 0, z: 0 },
            default_state: BlockState(0),
            entries,
        },
        4096,
    )
    .map_err(show)?;
    let owner = FractionalSurvival::new_controlled(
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
        ControlledSurvivalConfig::new(profile),
    )
    .map_err(show)?;
    let states = core::array::from_fn::<_, 7, _>(|i| StateMapping {
        state: BlockState([0, 10, 11, 12, 13, 14, 99][i]),
        external_id: [0, 701, 702, 703, 704, 705, 706][i],
    });
    let bindings =
        FiniteSurvivalBindings::new(profile, [501, 502, 503, 504, 505, 506, 507], &states)
            .map_err(show)?;
    Ok((owner, bindings))
}
#[test]
fn publication_guards_and_staged_bytes_do_not_change_actual_owner_or_grant_table_context()
-> Result<(), String> {
    let (owner, bindings) = fixture()?;
    let observe = || -> Result<_, String> {
        let v = owner.borrow_controlled_snapshot().map_err(show)?;
        Ok((
            owner.controlled_request().map_err(show)?,
            v.context(),
            v.actor().inventory.clone(),
            v.menu().clone(),
            v.table().clone(),
            v.resources(),
            v.ground().try_snapshot().map_err(show)?,
            v.world().capture_projection_source(4096).map_err(show)?,
            owner.accepted_actions(),
        ))
    };
    let before = observe()?;
    let mut metadata = binding().map_err(show)?;
    let initial = metadata.current().map_err(show)?;
    let pending = metadata.prepare_publication(initial).map_err(show)?;
    let proposed = pending.publication();
    let bytes = bindings
        .stage_current_menu_content(
            &owner.borrow_controlled_snapshot().map_err(show)?,
            proposed.container_id(),
            proposed.state_id(),
            InventoryLimits {
                maximum_payload_bytes: 512,
            },
        )
        .map_err(show)?;
    let decoded = decode_container_content(
        &bytes,
        InventoryLimits {
            maximum_payload_bytes: 512,
        },
    )
    .map_err(show)?;
    assert_eq!((decoded.container_id, decoded.content.state_id), (0, 1));
    assert!(decoded.content.slots.iter().all(Option::is_none));
    assert_eq!(decoded.content.carried, None);
    drop(pending);
    assert_eq!(metadata.current().map_err(show)?, initial);
    assert_eq!(observe()?, before);
    let next = metadata
        .prepare_publication(initial)
        .map_err(show)?
        .commit();
    assert_eq!(next, proposed);
    assert_eq!(observe()?, before);
    let table = metadata.prepare_open_table(next).map_err(show)?.commit();
    assert_eq!(table.kind(), Kind::Table);
    assert_eq!(
        owner.controlled_context().map_err(show)?,
        ControlledMenuContext::Player
    );
    assert_eq!(observe()?, before);
    metadata.close_connection();
    assert_eq!(observe()?, before);
    Ok(())
}
