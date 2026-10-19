//! Complete framed original transport simulations from the trusted post-login
//! boundary. No real client, authentication, listener or reference execution.
use super::*;

fn begin_early(c: &mut BoundedConnection<Script>, t: &Rc<RefCell<Trace>>) -> Result<(), String> {
    send(c, t, ServerboundGameplay::SelectedSlot(1))?;
    send(c, t, action(0, 1)?)?;
    send(c, t, action(3, 2)?)?;
    assert_eq!(c.bootstrap().gameplay().host().motion_tick(), Some(0));
    assert!(c.bootstrap().gameplay().host().ground_items().is_empty());
    Ok(())
}
fn tool_damage(c: &BoundedConnection<Script>) -> Result<Option<u32>, String> {
    Ok(c.bootstrap()
        .gameplay()
        .host()
        .actor()
        .map_err(show)?
        .inventory
        .slots()[1]
        .and_then(|s| s.wear())
        .map(|w| w.damage()))
}
fn ids(t: &Rc<RefCell<Trace>>) -> Result<Vec<i32>, String> {
    let bytes = t.borrow().output.clone();
    let mut input = bytes.as_slice();
    let mut ids = Vec::new();
    while !input.is_empty() {
        let packet = decode_uncompressed(
            input,
            FrameLimits {
                maximum_body_bytes: 262144,
                maximum_length_prefix_bytes: 5,
            },
        )
        .map_err(show)?
        .ok_or("incomplete output frame")?;
        ids.push(packet.id);
        input = &input[packet.consumed..];
    }
    Ok(ids)
}
#[test]
fn fragmented_one_early_stop_trusted_full_boundary_pickup_place_and_resume() -> Result<(), String> {
    let (mut c, t) = ready()?;
    begin_early(&mut c, &t)?;
    for next in 1..=14 {
        step(&mut c)?;
        assert_eq!(c.bootstrap().gameplay().host().motion_tick(), Some(next));
        assert_eq!(tool_damage(&c)?, Some(0));
        assert!(c.bootstrap().gameplay().host().ground_items().is_empty());
    }
    step(&mut c)?;
    assert_eq!(c.bootstrap().gameplay().host().motion_tick(), Some(15));
    assert_eq!(tool_damage(&c)?, Some(1));
    assert_eq!(c.bootstrap().gameplay().host().ground_items().len(), 1);
    for _ in 0..11 {
        step(&mut c)?;
    }
    assert!(c.bootstrap().gameplay().host().ground_items().is_empty());
    assert_eq!(
        c.bootstrap()
            .gameplay()
            .host()
            .actor()
            .map_err(show)?
            .inventory
            .slots()
            .iter()
            .flatten()
            .map(|s| s.count())
            .sum::<u32>(),
        10
    );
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
            sequence: 3,
        }),
    )?;
    let output = ids(&t)?;
    assert_eq!(
        output
            .windows(6)
            .filter(|w| *w == [0, 8, 0x12, 1, 0x65, 0])
            .count(),
        1
    );
    assert_eq!(
        output
            .windows(5)
            .filter(|w| *w == [0, 0x12, 0x7f, 0x4e, 0])
            .count(),
        1
    );
    let saved = SessionCustody::from_motion_parts(c.close_into_session_parts().map_err(show)?, ID);
    assert_eq!(saved.item_count(), 9);
    assert_eq!(
        saved
            .resource_snapshot()
            .ok_or("resources")?
            .ledger
            .spent_wear,
        1
    );
    let restored = decoded(&record(&saved)?)?;
    let resumed = crate::assembly::bootstrap_from_template(&restored, &yard()?)?;
    assert_eq!(
        resumed.gameplay().host().actor().map_err(show)?.inventory,
        &restored.actor().inventory
    );
    assert_eq!(
        resumed
            .gameplay()
            .host()
            .resource_snapshot()
            .map_err(show)?,
        saved.resource_snapshot().cloned()
    );
    assert!(!resumed.ready_for_actions());
    Ok(())
}
#[test]
fn delayed_tick_harvest_followed_by_actual_scripted_output_failure_preserves_custody()
-> Result<(), String> {
    let (mut c, t) = ready()?;
    begin_early(&mut c, &t)?;
    for _ in 0..14 {
        step(&mut c)?;
    }
    c.tick().map_err(show)?;
    assert_eq!(tool_damage(&c)?, Some(1));
    assert_eq!(c.bootstrap().gameplay().host().ground_items().len(), 1);
    t.borrow_mut().fail = true;
    assert!(c.poll().is_err());
    assert!(c.is_closed());
    let saved = SessionCustody::from_motion_parts(c.into_session_parts().map_err(show)?, ID);
    let resources = saved.resource_snapshot().ok_or("resources")?;
    assert_eq!(
        (
            resources.ledger.material_budget,
            resources.ledger.spent_wear,
            resources.ground.entries.len()
        ),
        (791, 1, 1)
    );
    let restored = decoded(&record(&saved)?)?;
    let resumed = crate::assembly::bootstrap_from_template(&restored, &yard()?)?;
    assert_eq!(
        resumed.gameplay().host().ground_items(),
        resources.ground.entries
    );
    assert_eq!(
        resumed.gameplay().host().actor().map_err(show)?.inventory,
        &restored.actor().inventory
    );
    Ok(())
}
