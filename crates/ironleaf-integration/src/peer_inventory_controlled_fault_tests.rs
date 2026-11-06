//! Lower private denial tests; ported original earned mining/pickup fixture.
//! Source draft only: not host authority, native-client or persistence evidence.
use super::*;
use crate::{
    actors::ActorState,
    edit_owner::ChunkEditor,
    flat_initialization::FlatContext,
    fractional_survival::{
        ControlledAction, ControlledMiningRules, ControlledSurvivalConfig, FractionalSurvival,
    },
    mining_progress::{MiningProgress, MiningTiming},
    survival_resources::{MaterialUnits, SurvivalResourceProfile},
};
use crate::{controlled_menu_binding::MenuBindingLimits, section_projection::StateMapping};
use ironleaf_java::gameplay::GameplayLimits;
use ironleaf_model::{BlockPos, BlockState, ChunkPos};
use ironleaf_sim::{
    crafting::{RecipeRules, SurvivalItems},
    inventory::{ClickButton, Inventory, InventoryAction, ItemId},
};
use ironleaf_world::{ChunkSnapshot, LocalBlockPos};

fn show(error: impl core::fmt::Debug) -> String {
    format!("{error:?}")
}
fn pos(x: i32, y: i32, z: i32) -> BlockPos {
    BlockPos { x, y, z }
}
fn items() -> SurvivalItems {
    SurvivalItems {
        log: ItemId(101),
        planks: ItemId(102),
        stick: ItemId(103),
        table: ItemId(104),
        cobblestone: ItemId(105),
        wooden_pickaxe: ItemId(106),
        stone_pickaxe: ItemId(107),
    }
}
fn context() -> FlatContext {
    FlatContext {
        dimension_id: 0,
        biome_id: 0,
        minimum_y: 0,
        maximum_y: 15,
    }
}
fn config() -> Result<ControlledSurvivalConfig, String> {
    let profile = SurvivalResourceProfile::new(
        items(),
        [
            BlockState(0),
            BlockState(10),
            BlockState(11),
            BlockState(12),
            BlockState(13),
            BlockState(14),
        ],
        RecipeRules::new(11, 19, 23).map_err(show)?,
        64,
    )
    .map_err(show)?
    .with_protected_solid(BlockState(99))
    .map_err(show)?;
    Ok(
        ControlledSurvivalConfig::new(profile).with_mining(ControlledMiningRules {
            log: MiningTiming::new(1, 1).map_err(show)?,
            wooden_stone: MiningTiming::new(3, 2).map_err(show)?,
            stone_stone: MiningTiming::new(3, 1).map_err(show)?,
            pickup_delay: 0,
        }),
    )
}
fn fresh() -> Result<FractionalSurvival, String> {
    let mut entries = Vec::new();
    for x in 0..16 {
        for z in 0..16 {
            entries.push((LocalBlockPos { x, y: 0, z }, BlockState(99)));
        }
    }
    // Original finite world source: two logs plus one table = wood24.
    for (x, z, state) in [(7, 8, 10), (8, 7, 10), (8, 9, 14)] {
        entries.push((LocalBlockPos { x, y: 1, z }, BlockState(state)));
    }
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
    FractionalSurvival::new_controlled(
        editor,
        ActorState {
            position: pos(8, 1, 8),
            inventory: Inventory::new(41, 41, 64).map_err(show)?,
        },
        context(),
        config()?,
    )
    .map_err(show)
}
fn act(owner: &mut FractionalSurvival, action: ControlledAction) -> Result<(), String> {
    owner
        .prepare_controlled_inventory(owner.controlled_request().map_err(show)?, action)
        .map_err(show)?
        .commit();
    Ok(())
}
fn click_action(slot: usize, button: ClickButton) -> ControlledAction {
    ControlledAction::Inventory(InventoryAction::Click { slot, button })
}
fn click(owner: &mut FractionalSurvival, slot: usize, button: ClickButton) -> Result<(), String> {
    act(owner, click_action(slot, button))
}
fn earned_logs() -> Result<(FractionalSurvival, MiningProgress, i32), String> {
    let mut owner = fresh()?;
    let mut progress = owner.controlled_mining_progress().map_err(show)?;
    let mut sequence = 0;
    for target in [pos(7, 1, 8), pos(8, 1, 7)] {
        sequence += 1;
        owner
            .prepare_controlled_start(&mut progress, sequence, target)
            .map_err(show)?
            .commit()
            .map_err(show)?;
        owner
            .prepare_controlled_tick(owner.controlled_tick().map_err(show)? + 1)
            .map_err(show)?
            .commit();
        sequence += 1;
        owner
            .prepare_controlled_harvest(
                &mut progress,
                owner.controlled_request().map_err(show)?,
                Some(sequence),
                target,
            )
            .map_err(show)?
            .commit();
        let id = owner
            .controlled_ground()
            .map_err(show)?
            .last()
            .ok_or("drop")?
            .id;
        owner
            .prepare_controlled_pickup(&mut progress, owner.controlled_request().map_err(show)?, id)
            .map_err(show)?
            .commit();
    }
    assert_eq!(
        owner.actor().map_err(show)?.inventory.slots()[0].map(|s| (s.item(), s.count())),
        Some((items().log, 2))
    );
    assert_eq!(
        owner.controlled_resources().map_err(show)?.source,
        MaterialUnits { wood: 24, stone: 0 }
    );
    Ok((owner, progress, sequence))
}

fn fixture() -> Result<
    (
        FractionalSurvival,
        HostPeerProtocol,
        ControlledMenuBinding,
        FiniteSurvivalBindings,
        MenuWireDeclaration,
    ),
    String,
> {
    let (mut owner, _, _) = earned_logs()?;
    // Real item is mined and picked up before being moved onto the cursor.
    click(&mut owner, 0, ClickButton::Left)?;
    let config = config()?;
    let maps = core::array::from_fn::<_, 7, _>(|i| StateMapping {
        state: BlockState([0, 10, 11, 12, 13, 14, 99][i]),
        external_id: [0, 701, 702, 703, 704, 705, 706][i],
    });
    let bindings =
        FiniteSurvivalBindings::new(config.profile(), [501, 502, 503, 504, 505, 506, 507], &maps)
            .map_err(show)?;
    let binding = ControlledMenuBinding::new(MenuBindingLimits::default()).map_err(show)?;
    let stamp = binding.current().map_err(show)?;
    let view = owner.borrow_controlled_snapshot().map_err(show)?;
    let projection = bindings.project_current(&view).map_err(show)?;
    drop(view);
    let mut peer = HostPeerInitialization::reserve(None)
        .map_err(show)?
        .initial_controlled(
            stamp,
            &projection,
            InventoryLimits {
                maximum_payload_bytes: 512,
            },
            GameplayLimits {
                maximum_payload_bytes: 64,
            },
        )
        .map_err(show)?;
    while peer.pop_output().is_some() {}
    let wire = MenuWireDeclaration::new(2, 3, 4, 1).map_err(show)?;
    Ok((owner, peer, binding, bindings, wire))
}
fn request(
    state_id: i32,
    slot: i16,
    carried: Option<PredictedStack>,
    changed_mask: u64,
    changed: Option<PredictedStack>,
) -> InventoryRequest {
    let mut predicted_slots = [None; 46];
    if changed_mask != 0 {
        predicted_slots[36] = changed;
    }
    InventoryRequest {
        state_id,
        slot,
        button: 0,
        mode: 0,
        changed_slots: u8::from(changed_mask != 0),
        changed_mask,
        predicted_slots,
        carried,
        opaque_components: false,
    }
}
fn invoke(
    owner: &mut FractionalSurvival,
    peer: &mut HostPeerProtocol,
    binding: &mut ControlledMenuBinding,
    bindings: &FiniteSurvivalBindings,
    wire: MenuWireDeclaration,
    input: ControlledPeerInput<'_>,
) -> Result<ControlledPeerTransition, ControlledPeerError> {
    owner.apply_controlled_peer_inventory(
        peer,
        input,
        ControlledPeerContext {
            binding,
            bindings,
            wire,
            limits: InventoryLimits {
                maximum_payload_bytes: 512,
            },
            tick: 2,
        },
    )
}
fn state(
    owner: &FractionalSurvival,
    peer: &HostPeerProtocol,
    binding: &ControlledMenuBinding,
) -> Result<String, String> {
    let view = owner.borrow_controlled_snapshot().map_err(show)?;
    Ok(format!(
        "{:?}|{:?}|{:?}|{:?}|{:?}|{:?}|{:?}|{:?}",
        view.actor().inventory.slots(),
        view.menu().cursor(),
        view.table().cells(),
        owner.controlled_ground().map_err(show)?,
        owner.controlled_resources().map_err(show)?,
        binding.current().map_err(show)?,
        peer.state.inventory_clicks.stored,
        (peer.state.inventory_state, peer.state.queued)
    ))
}
#[test]
fn model_prepare_faults_keep_real_cursor_inventory_ledger_history_and_output() -> Result<(), String>
{
    for fault in [
        PrepareFault::Stale,
        PrepareFault::Overflow,
        PrepareFault::Allocation,
        PrepareFault::Revision,
    ] {
        let (mut owner, mut peer, mut binding, bindings, wire) = fixture()?;
        let item = Some(PredictedStack {
            item_id: 501,
            count: 2,
            damage_hash: None,
        });
        let put = request(peer.inventory_state(), 36, None, 1u64 << 36, item);
        assert!(matches!(
            invoke(
                &mut owner,
                &mut peer,
                &mut binding,
                &bindings,
                wire,
                ControlledPeerInput::Click(&put)
            )
            .map_err(show)?,
            ControlledPeerTransition::Applied { .. }
        ));
        while peer.pop_output().is_some() {}
        let pick = request(peer.inventory_state(), 36, item, 1u64 << 36, None);
        assert!(matches!(
            invoke(
                &mut owner,
                &mut peer,
                &mut binding,
                &bindings,
                wire,
                ControlledPeerInput::Click(&pick)
            )
            .map_err(show)?,
            ControlledPeerTransition::Applied { .. }
        ));
        while peer.pop_output().is_some() {}
        assert!(
            owner
                .borrow_controlled_snapshot()
                .map_err(show)?
                .menu()
                .cursor()
                .is_some()
        );
        assert!(peer.state.inventory_clicks.length > 0);
        let before = state(&owner, &peer, &binding)?;
        PREPARE_FAULT.with(|slot| slot.set(Some(fault)));
        let try_put = request(peer.inventory_state(), 36, None, 1u64 << 36, item);
        assert!(matches!(
            invoke(
                &mut owner,
                &mut peer,
                &mut binding,
                &bindings,
                wire,
                ControlledPeerInput::Click(&try_put)
            ),
            Err(ControlledPeerError::Inventory(_))
        ));
        assert_eq!(state(&owner, &peer, &binding)?, before);
        PREPARE_FAULT.with(|slot| slot.set(Some(fault)));
        assert!(matches!(
            invoke(
                &mut owner,
                &mut peer,
                &mut binding,
                &bindings,
                wire,
                ControlledPeerInput::HandSwap { selected: 0 }
            ),
            Err(ControlledPeerError::Inventory(_))
        ));
        assert_eq!(state(&owner, &peer, &binding)?, before);
    }
    Ok(())
}
#[test]
fn early_invalid_click_refuses_without_consuming_prepare_fault() -> Result<(), String> {
    let (mut owner, mut peer, mut binding, bindings, wire) = fixture()?;
    PREPARE_FAULT.with(|slot| slot.set(Some(PrepareFault::Stale)));
    let bad = request(peer.inventory_state(), 999, None, 0, None);
    assert!(matches!(
        invoke(
            &mut owner,
            &mut peer,
            &mut binding,
            &bindings,
            wire,
            ControlledPeerInput::Click(&bad)
        )
        .map_err(show)?,
        ControlledPeerTransition::Refused {
            reason: InventoryRefusal::UnsupportedMode,
            ..
        }
    ));
    while peer.pop_output().is_some() {}
    let before = state(&owner, &peer, &binding)?;
    let item = Some(PredictedStack {
        item_id: 501,
        count: 2,
        damage_hash: None,
    });
    let good = request(peer.inventory_state(), 36, None, 1u64 << 36, item);
    assert!(matches!(
        invoke(
            &mut owner,
            &mut peer,
            &mut binding,
            &bindings,
            wire,
            ControlledPeerInput::Click(&good)
        ),
        Err(ControlledPeerError::Inventory(ControlledError::Stale))
    ));
    assert_eq!(state(&owner, &peer, &binding)?, before);
    Ok(())
}
