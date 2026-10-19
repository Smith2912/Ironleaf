//! Original scripted post-login coverage, not actual client/authentication proof.
//! Codec roundtrips use a synthetic epoch; the Unix case uses an owned store.
use super::*;
use ironleaf_sim::inventory::Stack;

fn place(hand: u8, sequence: i32, y: i32, x: i32) -> Result<ServerboundGameplay, String> {
    Ok(ServerboundGameplay::UseItemOn(gameplay::UseItemOn {
        hand,
        packed_position: ironleaf_java::packed_position::pack(x, y, 8).map_err(show)?,
        face: 1,
        relative_hit: [0.5; 3],
        inside: false,
        world_border_hit: false,
        sequence,
    }))
}

fn packet_frame(packet: ServerboundGameplay) -> Result<Vec<u8>, String> {
    let bytes = gameplay::encode_serverbound(
        &packet,
        GameplayLimits {
            maximum_payload_bytes: 64,
        },
    )
    .map_err(show)?;
    frame(packet.id(), bytes.as_bytes())
}

fn slot(c: &BoundedConnection<Script>, index: usize) -> Result<Option<Stack>, String> {
    Ok(c.bootstrap()
        .gameplay()
        .host()
        .actor()
        .map_err(show)?
        .inventory
        .slots()[index])
}

fn worn_offhand() -> Result<(BoundedConnection<Script>, Rc<RefCell<Trace>>), String> {
    let (mut c, t) = ready()?;
    mine(&mut c, &t)?;
    for _ in 0..11 {
        step(&mut c)?;
    }
    assert_eq!(slot(&c, 0)?.map(Stack::count), Some(9));
    material_action(&mut c, &t, 36, 0, 0, &[(36, 0)], 9)?;
    material_action(&mut c, &t, 45, 0, 0, &[(45, 9)], 0)?;
    assert_eq!(slot(&c, 40)?.map(Stack::count), Some(9));
    assert_eq!(c.bootstrap().gameplay().selected(), 1);
    assert_eq!(
        slot(&c, 1)?.and_then(Stack::wear).map(|w| w.damage()),
        Some(1)
    );
    Ok((c, t))
}

fn assert_reprojection(saved: &SessionCustody, target: BlockPos) -> Result<(), String> {
    let encoded = record(saved)?;
    let restored = decoded(&encoded)?;
    assert_eq!(record(&restored)?, encoded);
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
    assert_eq!(
        resumed
            .gameplay()
            .host()
            .editor()
            .block(target)
            .map_err(show)?,
        BlockState(9)
    );
    assert_eq!(
        resumed.gameplay().host().motion_tick(),
        saved.resource_snapshot().map(|r| r.ground.tick)
    );
    assert!(!resumed.ready_for_actions());
    Ok(())
}

#[test]
fn framed_split_merge_offhand_place_swap_drop_one_all_pickup_close_and_resume() -> Result<(), String>
{
    for split_at in [0, 1, 7, usize::MAX] {
        let (mut c, t) = worn_offhand()?;
        // Split and merge through menu45, then keep a live cursor during use.
        material_action(&mut c, &t, 45, 1, 0, &[(45, 4)], 5)?;
        material_action(&mut c, &t, 45, 0, 0, &[(45, 9)], 0)?;
        material_action(&mut c, &t, 45, 1, 0, &[(45, 4)], 5)?;
        let tool = slot(&c, 1)?;
        let tick = c.bootstrap().gameplay().host().motion_tick();
        let before = c
            .bootstrap()
            .gameplay()
            .host()
            .resource_snapshot()
            .map_err(show)?
            .ok_or("resources")?;
        // Coalesced hand0 (selected tool: refusal) then hand1 (offhand material).
        let mut pair = packet_frame(place(0, 5, -1, 9)?)?;
        pair.extend_from_slice(&packet_frame(place(1, 6, -1, 9)?)?);
        let split = split_at.min(pair.len() - 1);
        if split > 0 {
            t.borrow_mut().input.push_back(pair[..split].to_vec());
        }
        t.borrow_mut().input.push_back(pair[split..].to_vec());
        pump(&mut c)?;
        assert_eq!(slot(&c, 40)?.map(Stack::count), Some(3));
        assert_eq!(slot(&c, 1)?, tool);
        assert_eq!(
            c.bootstrap().gameplay().host().cursor().map(Stack::count),
            Some(5)
        );
        assert_eq!(c.bootstrap().gameplay().host().motion_tick(), tick);
        assert_eq!(
            c.bootstrap()
                .gameplay()
                .host()
                .editor()
                .block(BlockPos { x: 9, y: 0, z: 8 })
                .map_err(show)?,
            BlockState(9)
        );
        let after = c
            .bootstrap()
            .gameplay()
            .host()
            .resource_snapshot()
            .map_err(show)?
            .ok_or("resources")?;
        assert_eq!(after.ledger.material_budget, before.ledger.material_budget);
        assert_eq!(after.ledger.spent_wear, 1);
        assert_eq!(after.ground, before.ground);
        // Real seq0 keypresses repeat; neither can duplicate the material/tool.
        send(&mut c, &t, action(7, 0)?)?;
        assert_eq!(slot(&c, 40)?, tool);
        assert_eq!(slot(&c, 1)?.map(Stack::count), Some(3));
        send(&mut c, &t, action(7, 0)?)?;
        assert_eq!(slot(&c, 1)?, tool);
        // Start/cancel after the placement establishes fresh sequence ownership.
        send(&mut c, &t, action(0, 7)?)?;
        send(&mut c, &t, action(2, 8)?)?;
        inject(&mut c, &t, 0x13, &[0], true)?;
        assert!(c.bootstrap().gameplay().host().cursor().is_none());
        assert_eq!(slot(&c, 0)?.map(Stack::count), Some(5));
        send(&mut c, &t, ServerboundGameplay::SelectedSlot(0))?;
        // Independent retained numeric oracle:5 is ONE;4 is ALL, sequence0.
        send(&mut c, &t, action(5, 0)?)?;
        assert_eq!(slot(&c, 0)?.map(Stack::count), Some(4));
        send(&mut c, &t, action(4, 0)?)?;
        assert!(slot(&c, 0)?.is_none());
        assert_eq!(
            c.bootstrap()
                .gameplay()
                .host()
                .ground_items()
                .iter()
                .map(|i| i.stack.count())
                .collect::<Vec<_>>(),
            [1, 4]
        );
        for _ in 0..39 {
            step(&mut c)?;
        }
        assert_eq!(c.bootstrap().gameplay().host().ground_items().len(), 2);
        step(&mut c)?;
        // Eligibility is measured by the owned clock, not tick-call count.
        // The interval first reaches available_at; each following distinct
        // trusted interval collects one entry AND completes one motion step.
        let pickup_tick = c.bootstrap().gameplay().host().motion_tick();
        assert_eq!(c.bootstrap().gameplay().host().ground_items().len(), 2);
        assert!(
            c.bootstrap()
                .gameplay()
                .host()
                .ground_items()
                .iter()
                .all(|item| Some(item.available_at) == pickup_tick)
        );
        step(&mut c)?;
        assert_eq!(c.bootstrap().gameplay().host().ground_items().len(), 1);
        let first_pickup_tick = pickup_tick
            .ok_or("missing pickup clock")?
            .checked_add(1)
            .ok_or("pickup clock overflow")?;
        assert_eq!(
            c.bootstrap().gameplay().host().motion_tick(),
            Some(first_pickup_tick)
        );
        step(&mut c)?;
        assert!(c.bootstrap().gameplay().host().ground_items().is_empty());
        let second_pickup_tick = first_pickup_tick
            .checked_add(1)
            .ok_or("pickup clock overflow")?;
        assert_eq!(
            c.bootstrap().gameplay().host().motion_tick(),
            Some(second_pickup_tick)
        );
        assert_eq!(slot(&c, 0)?.map(Stack::count), Some(5));
        let saved =
            SessionCustody::from_motion_parts(c.close_into_session_parts().map_err(show)?, ID);
        assert_eq!(saved.item_count(), 9); // Eight material plus one worn tool.
        assert_eq!(
            saved.actor().inventory.slots()[40].map(Stack::count),
            Some(3)
        );
        assert_eq!(saved.actor().inventory.slots()[1], tool);
        assert_eq!(
            saved
                .resource_snapshot()
                .ok_or("resources")?
                .ledger
                .material_budget,
            791
        );
        assert_reprojection(&saved, BlockPos { x: 9, y: 0, z: 8 })?;
    }
    Ok(())
}

#[test]
fn failed_actual_scripted_write_retains_committed_offhand_world_and_source_at_v3_handback()
-> Result<(), String> {
    let (mut c, t) = worn_offhand()?;
    let tool = slot(&c, 1)?;
    let before = c
        .bootstrap()
        .gameplay()
        .host()
        .resource_snapshot()
        .map_err(show)?
        .ok_or("resources")?;
    let tick = c.bootstrap().gameplay().host().motion_tick();
    t.borrow_mut()
        .input
        .push_back(packet_frame(place(1, 5, -1, 9)?)?);
    for _ in 0..32 {
        c.poll().map_err(show)?;
        if slot(&c, 40)?.map(Stack::count) == Some(8) {
            break;
        }
    }
    assert_eq!(slot(&c, 40)?.map(Stack::count), Some(8));
    t.borrow_mut().fail = true;
    assert!(c.poll().is_err());
    assert!(c.is_closed());
    let saved = SessionCustody::from_motion_parts(c.into_session_parts().map_err(show)?, ID);
    assert_eq!(
        saved.actor().inventory.slots()[40].map(Stack::count),
        Some(8)
    );
    assert_eq!(saved.actor().inventory.slots()[1], tool);
    assert!(saved.actor().inventory.slots()[0].is_none());
    assert!(saved.cursor().cursor().is_none());
    let resources = saved.resource_snapshot().ok_or("resources")?;
    assert_eq!(
        resources.ledger.material_budget,
        before.ledger.material_budget
    );
    assert_eq!(resources.ledger.tool_budget, before.ledger.tool_budget);
    assert_eq!(resources.ledger.spent_wear, before.ledger.spent_wear);
    assert_eq!(resources.ground, before.ground);
    assert_eq!(Some(resources.ground.tick), tick);
    assert_reprojection(&saved, BlockPos { x: 9, y: 0, z: 8 })?;
    Ok(())
}

#[test]
fn pending_correction_then_ack_jump_land_offhand_place_and_stale_finish_keep_custody()
-> Result<(), String> {
    let (mut c, t) = ready()?;
    material_action(&mut c, &t, 36, 0, 0, &[(36, 0)], 8)?;
    material_action(&mut c, &t, 45, 0, 0, &[(45, 8)], 0)?;
    send(&mut c, &t, ServerboundGameplay::SelectedSlot(1))?;
    let before = c
        .bootstrap()
        .gameplay()
        .host()
        .resource_snapshot()
        .map_err(show)?;
    send(
        &mut c,
        &t,
        ServerboundGameplay::Move(gameplay::Movement {
            position: Some([15.0, 1.0, 8.5]),
            rotation: None,
            flags: 1,
        }),
    )?;
    let pending = c
        .bootstrap()
        .gameplay()
        .pending_teleport()
        .ok_or("correction")?;
    inject(&mut c, &t, 0x13, &[0], true)?;
    assert_eq!(slot(&c, 40)?.map(Stack::count), Some(8));
    assert_eq!(
        c.bootstrap()
            .gameplay()
            .host()
            .resource_snapshot()
            .map_err(show)?,
        before
    );
    assert_eq!(
        c.bootstrap().gameplay().pending_teleport().map(|p| p.id()),
        Some(pending.id())
    );
    let ack = teleport::encode_accept(
        TeleportAccept {
            id: pending.id(),
            position: pending.position(),
            yaw: 0.0,
            pitch: 0.0,
        },
        TeleportLimits {
            maximum_payload_bytes: 80,
        },
    )
    .map_err(show)?;
    inject(&mut c, &t, 0, ack.as_bytes(), true)?;
    assert!(
        c.bootstrap().ready_for_actions(),
        "correction ACK did not reopen action gate"
    );
    // Correction ACK alone does not settle deferred close; a placement must
    // reconcile without debiting until the trusted tick runs that close.
    send(&mut c, &t, place(1, 1, 0, 10)?)?;
    assert_eq!(slot(&c, 40)?.map(Stack::count), Some(8));
    assert_eq!(
        c.bootstrap()
            .gameplay()
            .host()
            .resource_snapshot()
            .map_err(show)?,
        before
    );
    step(&mut c).map_err(|error| format!("deferred close tick: {error}"))?;
    inject(&mut c, &t, 0x2b, &[16], true)?;
    send(
        &mut c,
        &t,
        ServerboundGameplay::Move(gameplay::Movement {
            position: Some([
                pending.position()[0],
                pending.position()[1] + 0.41999998688697815,
                pending.position()[2],
            ]),
            rotation: None,
            flags: 0,
        }),
    )?;
    step(&mut c).map_err(|error| format!("initial jump tick: {error}"))?;
    assert!(
        !c.bootstrap()
            .gameplay()
            .host()
            .motion_snapshot()
            .ok_or("motion")?
            .grounded
    );
    inject(&mut c, &t, 0x2b, &[0], true)?;
    for interval in 0..20 {
        step(&mut c).map_err(|error| format!("jump followup interval{interval}: {error}"))?;
    }
    assert!(
        c.bootstrap()
            .gameplay()
            .host()
            .motion_snapshot()
            .ok_or("motion")?
            .grounded
    );
    send(&mut c, &t, place(1, 2, 0, 10)?)?;
    assert_eq!(slot(&c, 40)?.map(Stack::count), Some(7));
    assert_eq!(
        slot(&c, 1)?.and_then(Stack::wear).map(|w| w.damage()),
        Some(0)
    );
    let inventory = c
        .bootstrap()
        .gameplay()
        .host()
        .actor()
        .map_err(show)?
        .inventory
        .clone();
    let resources = c
        .bootstrap()
        .gameplay()
        .host()
        .resource_snapshot()
        .map_err(show)?;
    // Reusing the committed prediction sequence is terminal refusal, not a
    // second placement or authority to finish a nonexistent mining attempt.
    assert!(send(&mut c, &t, action(3, 2)?).is_err());
    assert!(c.is_closed());
    let saved = SessionCustody::from_motion_parts(c.into_session_parts().map_err(show)?, ID);
    assert_eq!(saved.actor().inventory, inventory);
    assert_eq!(saved.resource_snapshot(), resources.as_ref());
    assert_reprojection(&saved, BlockPos { x: 10, y: 1, z: 8 })?;
    Ok(())
}

#[test]
fn framed_offhand_use_while_correction_pending_is_terminal_without_debit() -> Result<(), String> {
    let (mut c, t) = worn_offhand()?;
    let before = c
        .bootstrap()
        .gameplay()
        .host()
        .resource_snapshot()
        .map_err(show)?;
    let inventory = c
        .bootstrap()
        .gameplay()
        .host()
        .actor()
        .map_err(show)?
        .inventory
        .clone();
    send(
        &mut c,
        &t,
        ServerboundGameplay::Move(gameplay::Movement {
            position: Some([15.0, 1.0, 8.0]),
            rotation: None,
            flags: 1,
        }),
    )?;
    assert!(c.bootstrap().gameplay().pending_teleport().is_some());
    assert!(send(&mut c, &t, place(1, 5, -1, 9)?).is_err());
    assert!(c.is_closed());
    assert_eq!(
        c.bootstrap()
            .gameplay()
            .host()
            .editor()
            .block(BlockPos { x: 9, y: 0, z: 8 })
            .map_err(show)?,
        BlockState(2)
    );
    let saved = SessionCustody::from_motion_parts(c.into_session_parts().map_err(show)?, ID);
    assert_eq!(saved.actor().inventory, inventory);
    assert_eq!(saved.resource_snapshot(), before.as_ref());
    assert_eq!(
        saved.actor().inventory.slots()[40].map(Stack::count),
        Some(9)
    );
    Ok(())
}

#[cfg(unix)]
#[test]
fn unix_offhand_placement_checkpoint_reopen_and_failed_checkpoint_retain_full_owner_and_fence()
-> Result<(), String> {
    let root = Root::new()?;
    let (store, _) = SessionStore::open(&root.path, None)
        .map_err(show)?
        .prepare_bootstrap_reservation(&yard()?)
        .map_err(show)?;
    let (mut c, t) = worn_offhand()?;
    send(&mut c, &t, place(1, 5, -1, 9)?)?;
    let saved = SessionCustody::from_motion_parts(c.close_into_session_parts().map_err(show)?, ID);
    let expected = record(&saved)?;
    assert_eq!(
        saved.actor().inventory.slots()[40].map(Stack::count),
        Some(8)
    );
    assert_reprojection(&saved, BlockPos { x: 9, y: 0, z: 8 })?;
    let first = store.checkpoint(saved, deadline()).map_err(show)?;
    assert_eq!(first.generation, 1);
    drop(first);
    let bytes = fs::read(root.path.join("playable.ilpf")).map_err(show)?;
    let (store, reserved) = SessionStore::open(&root.path, Some(1))
        .map_err(show)?
        .prepare_bootstrap_reservation(&yard()?)
        .map_err(show)?;
    let resumed = custody(reserved.ok_or("resumed projection")?)?;
    assert_eq!(record(&resumed)?, expected);
    fs::write(
        root.path.join("playable.ilpf.tmp"),
        b"owned offhand failure sentinel",
    )
    .map_err(show)?;
    let failure = store
        .checkpoint(resumed, deadline())
        .err()
        .ok_or("temp collision accepted")?;
    assert_eq!(failure.error, CustodyStoreError::Save);
    assert!(failure.owner.as_ref().ok_or("writer lost")?.frozen);
    assert_eq!(
        record(failure.custody.as_ref().ok_or("custody lost")?)?,
        expected
    );
    assert_eq!(
        fs::read(root.path.join("playable.ilpf")).map_err(show)?,
        bytes
    );
    drop(failure);
    assert!(root.path.join(".ironleaf-writer.lock").is_file());
    assert!(SessionStore::open(&root.path, Some(1)).is_err());
    assert_eq!(
        fs::read(root.path.join("playable.ilpf")).map_err(show)?,
        bytes
    );
    assert_eq!(
        fs::read(root.path.join("playable.ilpf.tmp")).map_err(show)?,
        b"owned offhand failure sentinel"
    );
    Ok(())
}
