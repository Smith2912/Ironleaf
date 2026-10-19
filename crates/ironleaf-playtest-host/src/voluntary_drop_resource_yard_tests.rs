//! Original scripted post-login simulations; no actual account or client.
//! The Unix-only case also checkpoints and reopens an owned temporary directory.
use super::*;
use ironleaf_sim::inventory::Stack;

#[test]
fn fragmented_harvest_drop_cursor_pipeline_tool_drop_and_resume_keep_complete_custody()
-> Result<(), String> {
    for split_at in [0, 1, 7, usize::MAX] {
        let (mut c, t) = ready()?;
        mine(&mut c, &t)?;
        for _ in 0..11 {
            step(&mut c)?;
        }
        send(&mut c, &t, ServerboundGameplay::SelectedSlot(0))?;
        // Retained finite control facts bind literal5 to ONE and literal4 to
        // ALL. Distinct nine/one/seven counts make a reversed binding fail.
        send(&mut c, &t, action(5, 0)?)?;
        assert_eq!(
            c.bootstrap().gameplay().host().ground_items()[0]
                .stack
                .count(),
            1
        );
        material_action(&mut c, &t, 36, 0, 0, &[(36, 0)], 8)?;
        let base = c.bootstrap().gameplay().inventory_state();
        let outside = material_click(base, -999, 1, 0, &[], 7);
        let put = material_click(base, 36, 0, 0, &[(36, 7)], 0);
        let mut bytes = frame(0x12, &outside)?;
        bytes.extend_from_slice(&frame(0x12, &put)?);
        let split = split_at.min(bytes.len() - 1);
        if split != 0 {
            t.borrow_mut().input.push_back(bytes[..split].to_vec());
        }
        t.borrow_mut().input.push_back(bytes[split..].to_vec());
        pump(&mut c)?;
        assert_eq!(c.bootstrap().gameplay().inventory_refusals(), 0);
        send(&mut c, &t, action(4, 0)?)?;
        send(&mut c, &t, ServerboundGameplay::SelectedSlot(1))?;
        send(&mut c, &t, action(4, 0)?)?;
        let saved =
            SessionCustody::from_motion_parts(c.close_into_session_parts().map_err(show)?, ID);
        assert_eq!(saved.item_count(), 0);
        let resources = saved.resource_snapshot().ok_or("resources")?;
        assert_eq!(resources.ground.entries.len(), 4);
        assert_eq!(
            resources
                .ground
                .entries
                .iter()
                .filter(|i| i.stack.wear().is_none())
                .map(|i| i.stack.count())
                .sum::<u32>(),
            9
        );
        assert_eq!(
            resources
                .ground
                .entries
                .last()
                .and_then(|i| i.stack.wear())
                .map(|w| w.damage()),
            Some(1)
        );
        assert_eq!(resources.ledger.tool_budget, 1);
        assert_eq!(resources.ledger.spent_wear, 1);
        let restored = decoded(&record(&saved)?)?;
        assert_eq!(record(&restored)?, record(&saved)?);
        let resumed = crate::assembly::bootstrap_from_template(&restored, &yard()?)?;
        assert_eq!(
            resumed
                .gameplay()
                .host()
                .resource_snapshot()
                .map_err(show)?
                .as_ref(),
            Some(resources)
        );
        assert_eq!(
            resumed.gameplay().host().actor().map_err(show)?.inventory,
            &saved.actor().inventory
        );
    }
    Ok(())
}

#[test]
fn failed_drop_transport_write_hands_back_debited_cursor_and_exact_new_ground_item()
-> Result<(), String> {
    let (mut c, t) = ready()?;
    material_action(&mut c, &t, 36, 0, 0, &[(36, 0)], 8)?;
    let mut expected = c
        .bootstrap()
        .gameplay()
        .host()
        .resource_snapshot()
        .map_err(show)?
        .ok_or("resources")?;
    let outside = material_click(
        c.bootstrap().gameplay().inventory_state(),
        -999,
        1,
        0,
        &[],
        7,
    );
    t.borrow_mut().input.push_back(frame(0x12, &outside)?);
    for _ in 0..32 {
        c.poll().map_err(show)?;
        if c.bootstrap().gameplay().host().cursor().map(Stack::count) == Some(7) {
            break;
        }
    }
    assert_eq!(
        c.bootstrap().gameplay().host().cursor().map(Stack::count),
        Some(7)
    );
    let item = c.bootstrap().gameplay().host().ground_items()[0];
    assert_eq!(item.stack.count(), 1);
    t.borrow_mut().fail = true;
    assert!(c.poll().is_err());
    assert!(c.is_closed());
    let saved = SessionCustody::from_motion_parts(c.into_session_parts().map_err(show)?, ID);
    expected.ledger.revision += 1;
    expected.ground.revision += 1;
    expected.ground.next_id += 1;
    expected.ground.entries.push(item);
    assert_eq!(saved.resource_snapshot(), Some(&expected));
    assert_eq!(saved.cursor().cursor().map(Stack::count), Some(7));
    assert!(saved.actor().inventory.slots()[0].is_none());
    let restored = decoded(&record(&saved)?)?;
    assert_eq!(record(&restored)?, record(&saved)?);
    let resumed = crate::assembly::bootstrap_from_template(&restored, &yard()?)?;
    assert_eq!(
        resumed.gameplay().host().cursor().map(Stack::count),
        Some(7)
    );
    assert_eq!(resumed.gameplay().host().ground_items(), [item]);
    Ok(())
}

#[cfg(unix)]
#[test]
fn unix_voluntary_drop_checkpoint_reopens_and_failed_temp_keeps_ground_cursor_and_fence()
-> Result<(), String> {
    let root = Root::new()?;
    let (store, _) = SessionStore::open(&root.path, None)
        .map_err(show)?
        .prepare_bootstrap_reservation(&yard()?)
        .map_err(show)?;
    let (mut c, t) = ready()?;
    material_action(&mut c, &t, 36, 0, 0, &[(36, 0)], 8)?;
    material_action(&mut c, &t, -999, 1, 0, &[], 7)?;
    let saved = SessionCustody::from_motion_parts(c.close_into_session_parts().map_err(show)?, ID);
    let expected = record(&saved)?;
    assert_eq!(saved.cursor().cursor().map(Stack::count), Some(7));
    assert_eq!(
        saved.resource_snapshot().ok_or("resources")?.ground.entries[0]
            .stack
            .count(),
        1
    );
    let first = store.checkpoint(saved, deadline()).map_err(show)?;
    assert_eq!(first.generation, 1);
    drop(first);
    let bytes = fs::read(root.path.join("playable.ilpf")).map_err(show)?;
    let (store, reserved) = SessionStore::open(&root.path, Some(1))
        .map_err(show)?
        .prepare_bootstrap_reservation(&yard()?)
        .map_err(show)?;
    let candidate = custody(reserved.ok_or("saved projection")?)?;
    assert_eq!(record(&candidate)?, expected);
    fs::write(
        root.path.join("playable.ilpf.tmp"),
        b"owned voluntary-drop failure sentinel",
    )
    .map_err(show)?;
    let failure = store
        .checkpoint(candidate, deadline())
        .err()
        .ok_or("temp collision accepted")?;
    assert_eq!(failure.error, CustodyStoreError::Save);
    assert!(failure.owner.as_ref().ok_or("lost writer")?.frozen);
    assert_eq!(
        record(failure.custody.as_ref().ok_or("lost custody")?)?,
        expected
    );
    assert_eq!(
        fs::read(root.path.join("playable.ilpf")).map_err(show)?,
        bytes
    );
    assert_eq!(
        fs::read(root.path.join("playable.ilpf.tmp")).map_err(show)?,
        b"owned voluntary-drop failure sentinel"
    );
    drop(failure);
    assert!(root.path.join(".ironleaf-writer.lock").is_file());
    assert!(SessionStore::open(&root.path, Some(1)).is_err());
    assert_eq!(
        fs::read(root.path.join("playable.ilpf")).map_err(show)?,
        bytes
    );
    Ok(())
}
