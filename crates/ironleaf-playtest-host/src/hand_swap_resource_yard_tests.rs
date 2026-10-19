//! Scripted framed post-login transport; no actual account or client evidence.
use super::*;

fn pickup_material(state: i32) -> Vec<u8> {
    let mut bytes = vec![0];
    let (encoded, length) = ironleaf_wire::primitive::encode_varint(state);
    bytes.extend_from_slice(&encoded[..length]);
    bytes.extend_from_slice(&36i16.to_be_bytes());
    bytes.extend_from_slice(&[0, 0, 1]);
    bytes.extend_from_slice(&36i16.to_be_bytes());
    bytes.extend_from_slice(&[0, 1, 62, 8, 0, 0]);
    bytes
}
fn swap_frame() -> Result<Vec<u8>, String> {
    let packet = action(7, 0)?;
    let bytes = gameplay::encode_serverbound(
        &packet,
        GameplayLimits {
            maximum_payload_bytes: 64,
        },
    )
    .map_err(show)?;
    frame(packet.id(), bytes.as_bytes())
}

#[test]
fn framed_repeated_hand_swaps_keep_worn_tool_cursor_pending_drop_and_v3_resume()
-> Result<(), String> {
    for split in [0, 1, 5, 13] {
        let (mut c, t) = ready()?;
        let click = pickup_material(c.bootstrap().gameplay().inventory_state());
        inject(&mut c, &t, 0x12, &click, true)?;
        assert_eq!(
            c.bootstrap().gameplay().host().cursor().map(|s| s.count()),
            Some(8)
        );
        mine(&mut c, &t)?;
        let before = c
            .bootstrap()
            .gameplay()
            .host()
            .resource_snapshot()
            .map_err(show)?
            .ok_or("resources")?;
        assert_eq!(before.ledger.spent_wear, 1);
        assert_eq!(before.ground.entries.len(), 1);
        let ack = c.bootstrap().gameplay().pending_ack();
        let tick = c.bootstrap().gameplay().host().motion_tick();
        let revision = c
            .bootstrap()
            .gameplay()
            .host()
            .actor()
            .map_err(show)?
            .revision;
        let frame = swap_frame()?;
        let mut pair = frame.clone();
        pair.extend_from_slice(&frame);
        let split = split.min(pair.len());
        t.borrow_mut().input.push_back(pair[..split].to_vec());
        t.borrow_mut().input.push_back(pair[split..].to_vec());
        // Avoid an artificial zero-byte transport result for split0.
        t.borrow_mut().input.retain(|chunk| !chunk.is_empty());
        pump(&mut c)?;
        let gameplay = c.bootstrap().gameplay();
        assert_eq!(gameplay.selected(), 1);
        assert_eq!(gameplay.pending_ack(), ack);
        assert_eq!(gameplay.host().motion_tick(), tick);
        assert_eq!(
            gameplay.host().actor().map_err(show)?.revision,
            revision + 2
        );
        assert_eq!(
            gameplay.host().actor().map_err(show)?.inventory.slots()[1]
                .and_then(|s| s.wear())
                .map(|w| w.damage()),
            Some(1)
        );
        assert_eq!(
            gameplay.host().actor().map_err(show)?.inventory.slots()[40],
            None
        );
        assert_eq!(gameplay.host().cursor().map(|s| s.count()), Some(8));
        assert_eq!(
            gameplay
                .host()
                .resource_snapshot()
                .map_err(show)?
                .ok_or("resources")?
                .ground,
            before.ground
        );
        // A third real keypress leaves the worn tool in offhand at handback.
        send(&mut c, &t, action(7, 0)?)?;
        let closed_menu = split == 5;
        if closed_menu {
            inject(&mut c, &t, 0x13, &[0], true)?;
        }
        let saved =
            SessionCustody::from_motion_parts(c.close_into_session_parts().map_err(show)?, ID);
        assert_eq!(
            saved.cursor().cursor().map(|s| s.count()),
            if closed_menu { None } else { Some(8) }
        );
        if closed_menu {
            assert_eq!(
                saved.actor().inventory.slots()[0].map(|s| s.count()),
                Some(8)
            );
        }
        assert_eq!(saved.actor().inventory.slots()[1], None);
        assert_eq!(
            saved.actor().inventory.slots()[40]
                .and_then(|s| s.wear())
                .map(|w| w.damage()),
            Some(1)
        );
        let restored = decoded(&record(&saved)?)?;
        assert_eq!(record(&restored)?, record(&saved)?);
        let resumed = crate::assembly::bootstrap_from_template(&restored, &yard()?)?;
        assert_eq!(
            resumed.gameplay().host().actor().map_err(show)?.inventory,
            &saved.actor().inventory
        );
        assert_eq!(resumed.gameplay().host().cursor(), saved.cursor().cursor());
        assert_eq!(
            resumed
                .gameplay()
                .host()
                .resource_snapshot()
                .map_err(show)?
                .as_ref(),
            saved.resource_snapshot()
        );
        assert_eq!(resumed.gameplay().host().motion_tick(), tick);
    }
    Ok(())
}

#[test]
fn failed_framed_swap_write_returns_committed_tool_and_cursor_without_reverting_items()
-> Result<(), String> {
    let (mut c, t) = ready()?;
    inject(&mut c, &t, 0x12, &pickup_material(0), true)?;
    send(&mut c, &t, ServerboundGameplay::SelectedSlot(1))?;
    let before = c
        .bootstrap()
        .gameplay()
        .host()
        .resource_snapshot()
        .map_err(show)?
        .ok_or("resources")?;
    t.borrow_mut().input.push_back(swap_frame()?);
    for _ in 0..32 {
        c.poll().map_err(show)?;
        if c.bootstrap()
            .gameplay()
            .host()
            .actor()
            .map_err(show)?
            .inventory
            .slots()[40]
            .is_some()
        {
            break;
        }
    }
    assert!(
        c.bootstrap()
            .gameplay()
            .host()
            .actor()
            .map_err(show)?
            .inventory
            .slots()[40]
            .is_some()
    );
    t.borrow_mut().fail = true;
    assert!(c.poll().is_err());
    assert!(c.is_closed());
    let saved = SessionCustody::from_motion_parts(c.into_session_parts().map_err(show)?, ID);
    assert_eq!(saved.actor().inventory.slots()[1], None);
    assert_eq!(
        saved.actor().inventory.slots()[40]
            .and_then(|s| s.wear())
            .map(|w| w.damage()),
        Some(0)
    );
    assert_eq!(saved.cursor().cursor().map(|s| s.count()), Some(8));
    let after = saved.resource_snapshot().ok_or("resources")?;
    assert_eq!(after.ledger.material_budget, before.ledger.material_budget);
    assert_eq!(after.ledger.spent_wear, before.ledger.spent_wear);
    assert_eq!(after.ground, before.ground);
    assert_eq!(record(&decoded(&record(&saved)?)?)?, record(&saved)?);
    Ok(())
}
