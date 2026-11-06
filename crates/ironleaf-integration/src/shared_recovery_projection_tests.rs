// Original synthetic projection only: no authenticated session or delivery.
use super::*;
use ironleaf_model::BlockState;
use ironleaf_sim::inventory::ItemId;

fn profile() -> SurvivalProfile {
    SurvivalProfile {
        binding: [1; 16],
        items: [10, 11, 12, 13, 14, 15, 16],
        states: [0, 1, 2, 3, 4, 5].map(BlockState),
        tool_durability: [60, 131],
        stack_limit: 64,
        protected: vec![],
    }
}
fn show(error: impl std::fmt::Debug) -> String {
    format!("{error:?}")
}

#[test]
fn recovery_plan_preserves_actual_inputs_and_publishes_open_content_selected() -> Result<(), String>
{
    let stored = profile();
    let mapping = SharedPeerProfile::new(&stored, [21, 22, 23, 24, 25, 26, 27]).map_err(show)?;
    let mut inventory = Inventory::new(41, 41, 64).map_err(show)?;
    let hotbar = Stack::new(ItemId(10), 2).map_err(show)?;
    let main = Stack::new(ItemId(11), 3).map_err(show)?;
    let offhand = Stack::new(ItemId(12), 4).map_err(show)?;
    let _ = inventory.set_slot(0, Some(hotbar)).map_err(show)?;
    let _ = inventory.set_slot(9, Some(main)).map_err(show)?;
    let _ = inventory.set_slot(40, Some(offhand)).map_err(show)?;
    let cursor = Stack::new(ItemId(13), 5).map_err(show)?;
    let mut table = [None; 9];
    table[0] = Some(Stack::new(ItemId(14), 6).map_err(show)?);
    let before = inventory.clone();
    let limits = InventoryLimits {
        maximum_payload_bytes: 512,
    };
    let result = prepare_shared_recovery(RecoveryInputs {
        profile: &mapping,
        stored_profile: &stored,
        player: [4; 16],
        table_owner: Some([4; 16]),
        inventory: &inventory,
        cursor: Some(cursor),
        table: &table,
        wire: MenuWireDeclaration::new(0x7e, 0x7f, 0x13, 9).map_err(show)?,
        inventory_limits: limits,
        gameplay_limits: GameplayLimits {
            maximum_payload_bytes: 64,
        },
    })
    .map_err(show)?;
    assert_eq!(result.binding.current().map_err(show)?, result.publication);
    let packets = result.plan.packets();
    assert_eq!(packets.len(), 3);
    assert_eq!(
        [packets[0].id(), packets[1].id(), packets[2].id()],
        [0x7e, 0x12, 0x6b]
    );
    let content =
        ironleaf_java::gameplay_inventory::decode_container_content(packets[1].bytes(), limits)
            .map_err(show)?;
    assert_eq!(content.container_id, result.publication.container_id());
    assert_eq!(content.content.state_id, result.publication.state_id());
    assert_eq!(content.content.slots[0], None);
    assert_eq!(
        content.content.slots[1].map(|v| (v.item_id, v.count)),
        Some((25, 6))
    );
    assert_eq!(
        content.content.slots[10].map(|v| (v.item_id, v.count)),
        Some((22, 3))
    );
    assert_eq!(
        content.content.slots[37].map(|v| (v.item_id, v.count)),
        Some((21, 2))
    );
    assert_eq!(
        content.content.carried.map(|v| (v.item_id, v.count)),
        Some((24, 5))
    );
    assert!(
        !content
            .content
            .slots
            .iter()
            .flatten()
            .any(|v| v.item_id == 23)
    );
    assert_eq!(inventory, before);
    assert_eq!(inventory.slots()[40], Some(offhand));
    Ok(())
}

#[test]
fn recovery_refuses_wrong_owner_and_player_crafting_custody_without_changes() -> Result<(), String>
{
    let stored = profile();
    let mapping = SharedPeerProfile::new(&stored, [21, 22, 23, 24, 25, 26, 27]).map_err(show)?;
    let mut inventory = Inventory::new(41, 41, 64).map_err(show)?;
    let stack = Stack::new(ItemId(10), 1).map_err(show)?;
    let table = [Some(stack); 9];
    let wire = MenuWireDeclaration::new(0x7e, 0x7f, 0x13, 9).map_err(show)?;
    assert!(matches!(
        prepare_shared_recovery(RecoveryInputs {
            profile: &mapping,
            stored_profile: &stored,
            player: [4; 16],
            table_owner: Some([5; 16]),
            inventory: &inventory,
            cursor: None,
            table: &table,
            wire,
            inventory_limits: InventoryLimits {
                maximum_payload_bytes: 512
            },
            gameplay_limits: GameplayLimits {
                maximum_payload_bytes: 64
            }
        }),
        Err(RecoveryProjectionError::Owner)
    ));
    let _ = inventory.set_slot(36, Some(stack)).map_err(show)?;
    assert!(matches!(
        prepare_shared_recovery(RecoveryInputs {
            profile: &mapping,
            stored_profile: &stored,
            player: [4; 16],
            table_owner: Some([4; 16]),
            inventory: &inventory,
            cursor: None,
            table: &table,
            wire,
            inventory_limits: InventoryLimits {
                maximum_payload_bytes: 512
            },
            gameplay_limits: GameplayLimits {
                maximum_payload_bytes: 64
            }
        }),
        Err(RecoveryProjectionError::Shape)
    ));
    assert_eq!(inventory.slots()[36], Some(stack));
    let _ = inventory.set_slot(36, None).map_err(show)?;
    assert!(matches!(
        prepare_shared_recovery(RecoveryInputs {
            profile: &mapping,
            stored_profile: &stored,
            player: [4; 16],
            table_owner: Some([4; 16]),
            inventory: &inventory,
            cursor: None,
            table: &table,
            wire,
            inventory_limits: InventoryLimits {
                maximum_payload_bytes: 1
            },
            gameplay_limits: GameplayLimits {
                maximum_payload_bytes: 64
            }
        }),
        Err(RecoveryProjectionError::Plan(_))
    ));
    assert!(inventory.slots().iter().all(Option::is_none));
    assert_eq!(table, [Some(stack); 9]);
    Ok(())
}

#[test]
fn retained_table_staging_withdraws_without_mutating_original_custody() -> Result<(), String> {
    let inventory = Inventory::new(41, 41, 64).map_err(show)?;
    let session = InventorySession::default();
    let stack = Stack::new(ItemId(10), 4).map_err(show)?;
    let mut table = [None; 9];
    table[0] = Some(stack);
    let staged = stage_recovery_inventory(
        &inventory,
        &session,
        &table,
        InventoryAction::Click {
            slot: 41,
            button: ironleaf_sim::inventory::ClickButton::Left,
        },
    )
    .map_err(show)?;
    assert_eq!(staged.table[0], None);
    assert_eq!(staged.session.cursor(), Some(stack));
    assert_eq!(staged.session.revision(), session.revision() + 1);
    assert_eq!(staged.player, inventory);
    assert_eq!(table[0], Some(stack));
    assert_eq!(session.cursor(), None);
    Ok(())
}
