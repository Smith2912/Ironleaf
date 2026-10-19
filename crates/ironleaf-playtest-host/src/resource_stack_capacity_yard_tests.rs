//! Original bounded framed capacity checks; no actual account/client or filesystem.
use super::*;
#[path = "collect_cursor_resource_yard_tests.rs"]
mod collect_cursor_resource_yard_tests;
#[path = "held_item_placement_yard_tests.rs"]
mod held_item_placement_yard_tests;
#[path = "voluntary_drop_resource_yard_tests.rs"]
mod voluntary_drop_resource_yard_tests;

fn material_click(
    state: i32,
    slot: i16,
    button: u8,
    mode: u8,
    changed: &[(i16, u8)],
    carried: u8,
) -> Vec<u8> {
    fn vi(out: &mut Vec<u8>, value: i32) {
        let (bytes, length) = ironleaf_wire::primitive::encode_varint(value);
        out.extend_from_slice(&bytes[..length]);
    }
    fn stack(out: &mut Vec<u8>, count: u8) {
        if count == 0 {
            out.push(0);
            return;
        }
        out.push(1);
        vi(out, 62);
        vi(out, i32::from(count));
        out.extend_from_slice(&[0, 0]);
    }
    let mut out = vec![0];
    vi(&mut out, state);
    out.extend_from_slice(&slot.to_be_bytes());
    out.extend_from_slice(&[button, mode]);
    vi(&mut out, changed.len() as i32);
    for &(slot, count) in changed {
        out.extend_from_slice(&slot.to_be_bytes());
        stack(&mut out, count);
    }
    stack(&mut out, carried);
    out
}
fn material_action(
    c: &mut BoundedConnection<Script>,
    t: &Rc<RefCell<Trace>>,
    slot: i16,
    button: u8,
    mode: u8,
    changed: &[(i16, u8)],
    carried: u8,
) -> Result<(), String> {
    let state = c.bootstrap().gameplay().inventory_state();
    inject(
        c,
        t,
        0x12,
        &material_click(state, slot, button, mode, changed, carried),
        true,
    )?;
    assert_eq!(c.bootstrap().gameplay().inventory_refusals(), 0);
    Ok(())
}

#[test]
fn framed_harvest_pickup_nine_stack_cursor_merge_and_v3_reprojection_preserve_source()
-> Result<(), String> {
    let (mut c, t) = ready()?;
    let before = c
        .bootstrap()
        .gameplay()
        .host()
        .resource_snapshot()
        .map_err(show)?
        .ok_or("resources")?;
    mine(&mut c, &t)?;
    for _ in 0..11 {
        step(&mut c)?;
    }
    let inventory = c
        .bootstrap()
        .gameplay()
        .host()
        .actor()
        .map_err(show)?
        .inventory;
    assert_eq!(inventory.max_count(), 64);
    assert_eq!(inventory.slots()[0].map(|s| s.count()), Some(9));
    assert!(c.bootstrap().gameplay().host().ground_items().is_empty());
    material_action(&mut c, &t, 36, 0, 0, &[(36, 0)], 9)?;
    material_action(&mut c, &t, 9, 0, 0, &[(9, 9)], 0)?;
    material_action(&mut c, &t, 9, 0, 1, &[(9, 0), (36, 9)], 0)?;
    material_action(&mut c, &t, 36, 1, 0, &[(36, 4)], 5)?;
    material_action(&mut c, &t, 36, 0, 0, &[(36, 9)], 0)?;
    inject(&mut c, &t, 0x13, &[0], true)?;
    let saved = SessionCustody::from_motion_parts(c.close_into_session_parts().map_err(show)?, ID);
    assert_eq!(saved.item_count(), 10);
    assert_eq!(
        saved.actor().inventory.slots()[0].map(|s| s.count()),
        Some(9)
    );
    assert_eq!(
        saved.actor().inventory.slots()[1]
            .and_then(|s| s.wear())
            .map(|w| w.damage()),
        Some(1)
    );
    let resources = saved.resource_snapshot().ok_or("resources")?;
    assert_eq!(
        resources.ledger.material_budget,
        before.ledger.material_budget
    );
    assert_eq!(resources.ledger.tool_budget, 1);
    assert_eq!(resources.ledger.spent_wear, 1);
    let saved_record = record(&saved)?;
    let restored = decoded(&saved_record)?;
    assert_eq!(record(&restored)?, saved_record);
    let mut resumed = crate::assembly::bootstrap_from_template(&restored, &yard()?)?;
    assert_eq!(
        resumed.gameplay().host().actor().map_err(show)?.inventory,
        &saved.actor().inventory
    );
    assert_eq!(
        resumed
            .gameplay()
            .host()
            .resource_snapshot()
            .map_err(show)?,
        Some(resources.clone())
    );
    assert!(!resumed.ready_for_actions());
    let mut projected = None;
    while let Some(packet) = resumed.pop_output() {
        if packet.id() == 0x12 {
            if let InventoryPayload::Content(content) =
                gameplay_inventory::decode_inventory_payload(
                    packet.id(),
                    packet.as_bytes(),
                    ironleaf_java::gameplay_inventory::InventoryLimits {
                        maximum_payload_bytes: 512,
                    },
                )
                .map_err(show)?
            {
                projected = Some(content);
            }
        }
    }
    assert_eq!(
        projected.ok_or("inventory projection")?.slots[36].map(|s| s.count),
        Some(9)
    );
    Ok(())
}

#[test]
fn old_eight_capacity_resource_record_refuses_new_template_without_refill_or_borrow_loss()
-> Result<(), String> {
    let fresh = custody(yard()?)?;
    let mut old_record = record(&fresh)?;
    // Encode an old policy fixture, changing capacity metadata only. The exact
    // authored world, starter quantities, wear and source budgets are unchanged.
    old_record.actors.entries[0].maximum_stack_count = 8;
    old_record
        .resources
        .as_mut()
        .ok_or("resources")?
        .profile
        .resource_stack_limit = 8;
    validate_playable_record(&old_record, LIMITS).map_err(show)?;
    let old = decoded(&old_record)?;
    let before = record(&old)?;
    let before_bytes =
        ironleaf_storage::playable::encode_playable_record(&before, LIMITS).map_err(show)?;
    assert_eq!(before, old_record);
    let resources = old.resource_snapshot().ok_or("resources")?.clone();
    assert!(ToolResourceBoundary::capture(&resources).is_ok());
    assert!(crate::assembly::bootstrap_from_template(&old, &yard()?).is_err());
    assert_eq!(record(&old)?, before);
    assert_eq!(
        ironleaf_storage::playable::encode_playable_record(&record(&old)?, LIMITS).map_err(show)?,
        before_bytes
    );
    assert_eq!(old.actor().inventory.max_count(), 8);
    assert_eq!(old.item_count(), 9);
    assert_eq!(old.resource_snapshot(), Some(&resources));
    assert_eq!(resources.ledger.material_budget, 791);
    assert_eq!(resources.ledger.tool_budget, 1);
    assert_eq!(resources.ledger.spent_wear, 0);
    Ok(())
}
