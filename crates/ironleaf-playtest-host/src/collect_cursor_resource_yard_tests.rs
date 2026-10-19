//! Original framed multi-slot sequences; no actual account, client or disk save.
use super::*;
use ironleaf_sim::inventory::Stack;

fn scatter(
    c: &mut BoundedConnection<Script>,
    t: &Rc<RefCell<Trace>>,
    count: u8,
) -> Result<(), String> {
    material_action(c, t, 36, 0, 0, &[(36, 0)], count)?;
    for (step, slot) in [9, 1, 45].into_iter().enumerate() {
        material_action(c, t, slot, 1, 0, &[(slot, 1)], count - step as u8 - 1)?;
    }
    Ok(())
}

#[test]
fn framed_harvest_collect_hand_swap_place_stale_close_and_resume_preserve_custody()
-> Result<(), String> {
    for split_at in [0, 1, 7, usize::MAX] {
        let (mut c, t) = ready()?;
        mine(&mut c, &t)?;
        for _ in 0..11 {
            step(&mut c)?;
        }
        scatter(&mut c, &t, 9)?;
        // The worn tool trades places with the one offhand material. Collection
        // must then consume that hotbar material and leave the tool untouched.
        send(&mut c, &t, action(7, 0)?)?;
        let base = c.bootstrap().gameplay().inventory_state();
        let collect = material_click(base, 36, 0, 6, &[(1, 0), (9, 0), (37, 0)], 9);
        let put = material_click(base, 36, 0, 0, &[(36, 9)], 0);
        let mut pair = frame(0x12, &collect)?;
        pair.extend_from_slice(&frame(0x12, &put)?);
        let split = split_at.min(pair.len() - 1);
        if split != 0 {
            t.borrow_mut().input.push_back(pair[..split].to_vec());
        }
        t.borrow_mut().input.push_back(pair[split..].to_vec());
        pump(&mut c)?;
        assert_eq!(c.bootstrap().gameplay().inventory_refusals(), 0);
        assert!(c.bootstrap().gameplay().host().cursor().is_none());
        assert_eq!(
            c.bootstrap()
                .gameplay()
                .host()
                .actor()
                .map_err(show)?
                .inventory
                .slots()[0]
                .map(Stack::count),
            Some(9)
        );
        send(&mut c, &t, action(7, 0)?)?;
        inject(&mut c, &t, 0x13, &[0], true)?;
        send(&mut c, &t, ServerboundGameplay::SelectedSlot(0))?;
        send(
            &mut c,
            &t,
            ServerboundGameplay::UseItemOn(gameplay::UseItemOn {
                hand: 0,
                packed_position: ironleaf_java::packed_position::pack(9, -1, 8).map_err(show)?,
                face: 1,
                relative_hit: [0.5; 3],
                inside: false,
                world_border_hit: false,
                sequence: 5,
            }),
        )?;
        assert_eq!(
            c.bootstrap()
                .gameplay()
                .host()
                .editor()
                .block(BlockPos { x: 9, y: 0, z: 8 })
                .map_err(show)?,
            BlockState(9)
        );
        let before = c
            .bootstrap()
            .gameplay()
            .host()
            .actor()
            .map_err(show)?
            .inventory
            .clone();
        // The hand-swap/close publications expired this prior collect window.
        inject(&mut c, &t, 0x12, &collect, true)?;
        assert_eq!(c.bootstrap().gameplay().inventory_refusals(), 1);
        assert_eq!(
            c.bootstrap()
                .gameplay()
                .host()
                .actor()
                .map_err(show)?
                .inventory,
            &before
        );
        assert!(c.bootstrap().gameplay().host().cursor().is_none());
        let saved =
            SessionCustody::from_motion_parts(c.close_into_session_parts().map_err(show)?, ID);
        assert_eq!(
            saved.actor().inventory.slots()[0].map(Stack::count),
            Some(8)
        );
        assert_eq!(
            saved.actor().inventory.slots()[1]
                .and_then(Stack::wear)
                .map(|w| w.damage()),
            Some(1)
        );
        assert!(
            saved.actor().inventory.slots()[36..]
                .iter()
                .all(Option::is_none)
        );
        assert!(
            saved
                .resource_snapshot()
                .ok_or("resources")?
                .ground
                .entries
                .is_empty()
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
                .editor()
                .block(BlockPos { x: 9, y: 0, z: 8 })
                .map_err(show)?,
            BlockState(9)
        );
        assert_eq!(
            resumed
                .gameplay()
                .host()
                .resource_snapshot()
                .map_err(show)?
                .as_ref(),
            saved.resource_snapshot()
        );
    }
    Ok(())
}

#[test]
fn failed_collect_transport_write_retains_committed_multi_slot_cursor_at_handback()
-> Result<(), String> {
    let (mut c, t) = ready()?;
    scatter(&mut c, &t, 8)?;
    let mut expected = c
        .bootstrap()
        .gameplay()
        .host()
        .resource_snapshot()
        .map_err(show)?
        .ok_or("resources")?;
    let collect = material_click(
        c.bootstrap().gameplay().inventory_state(),
        36,
        1,
        6,
        &[(1, 0), (9, 0), (45, 0)],
        8,
    );
    t.borrow_mut().input.push_back(frame(0x12, &collect)?);
    for _ in 0..32 {
        c.poll().map_err(show)?;
        if c.bootstrap().gameplay().host().cursor().map(Stack::count) == Some(8) {
            break;
        }
    }
    assert_eq!(
        c.bootstrap().gameplay().host().cursor().map(Stack::count),
        Some(8)
    );
    t.borrow_mut().fail = true;
    assert!(c.poll().is_err());
    assert!(c.is_closed());
    let saved = SessionCustody::from_motion_parts(c.into_session_parts().map_err(show)?, ID);
    assert_eq!(saved.cursor().cursor().map(Stack::count), Some(8));
    for slot in [0, 9, 36, 40] {
        assert!(saved.actor().inventory.slots()[slot].is_none());
    }
    assert_eq!(
        saved.actor().inventory.slots()[1]
            .and_then(Stack::wear)
            .map(|w| w.damage()),
        Some(0)
    );
    expected.ledger.revision += 1;
    assert_eq!(saved.resource_snapshot(), Some(&expected));
    let restored = decoded(&record(&saved)?)?;
    assert_eq!(record(&restored)?, record(&saved)?);
    let resumed = crate::assembly::bootstrap_from_template(&restored, &yard()?)?;
    assert_eq!(
        resumed.gameplay().host().cursor().map(Stack::count),
        Some(8)
    );
    assert_eq!(
        resumed.gameplay().host().actor().map_err(show)?.inventory,
        &saved.actor().inventory
    );
    Ok(())
}
