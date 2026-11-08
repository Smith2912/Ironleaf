// Test-only model observation while a private peer and synthetic binding exist.
// Peer history is private to its module; replay behavior below checks it indirectly.
fn peer_test_state(owner: &SharedAlphaOwner) -> Result<String, String> {
    let a = owner
        .actors
        .view(owner.players[0].actor)
        .map_err(|e| format!("{e:?}"))?;
    let b = owner
        .actors
        .view(owner.players[1].actor)
        .map_err(|e| format!("{e:?}"))?;
    let blocks = (
        owner
            .world
            .block(BlockPos { x: 0, y: 0, z: 0 })
            .map_err(|e| format!("{e:?}"))?,
        owner
            .world
            .block(BlockPos { x: 1, y: 0, z: 0 })
            .map_err(|e| format!("{e:?}"))?,
    );
    Ok(format!(
        "{:?}",
        (
            (
                a.revision,
                a.inventory,
                owner.players[0].cursor.cursor(),
                owner.players[0].cursor.revision(),
                owner.players[0].motion
            ),
            (
                b.revision,
                b.inventory,
                owner.players[1].cursor.cursor(),
                owner.players[1].cursor.revision(),
                owner.players[1].motion
            ),
            (
                owner.world.revision(),
                blocks,
                &owner.ledger,
                &owner.table,
                owner.table_owner,
                &owner.ground
            ),
            (
                owner.players[0].peer.as_ref().map(|p| p.output_pending()),
                owner.players[1].peer.as_ref().map(|p| p.output_pending())
            )
        )
    ))
}
fn peer_test_applied(
    result: Result<SharedPeerTransition, SharedPeerTransactionError>,
) -> Result<SharedInventoryIntent, String> {
    match result {
        Ok(SharedPeerTransition {
            outcome: SharedPeerOutcome::Applied,
            inventory: Some(intent),
        }) => Ok(intent),
        Ok(SharedPeerTransition {
            outcome: SharedPeerOutcome::DragCollected(_),
            inventory: None,
        }) => Err("unexpected drag collection".into()),
        Ok(SharedPeerTransition {
            outcome: SharedPeerOutcome::Refused(_),
            inventory: None,
        }) => Err("unexpected refusal".into()),
        Ok(_) => Err("inconsistent transition".into()),
        Err(error) => Err(format!("{error:?}")),
    }
}
fn peer_test_resync(peer: &mut SharedPeerProtocol, expected_state: i32) -> Result<(), String> {
    let packet = peer.pop().ok_or("missing resync")?;
    let payload = ironleaf_java::gameplay_inventory::decode_inventory_payload(
        packet.id(),
        packet.bytes(),
        ironleaf_java::gameplay_inventory::InventoryLimits {
            maximum_payload_bytes: 512,
        },
    )
    .map_err(|e| format!("{e:?}"))?;
    match payload {
        ironleaf_java::gameplay_inventory::InventoryPayload::Content(content) => {
            assert_eq!(content.state_id, expected_state);
            assert_eq!(
                content.slots[37].map(|stack| (stack.item_id, stack.count)),
                Some((203, 2))
            );
            assert_eq!(content.carried, None);
        }
        _ => return Err("resync is not content".into()),
    }
    assert!(peer.pop().is_none());
    Ok(())
}
// Synthetic associations, IDs and packets only; no authentication or client claim.
#[test]
fn private_two_peer_transactions_preserve_custody_and_refuse_stale_work() -> Result<(), String> {
    use ironleaf_java::gameplay::GameplayLimits;
    use ironleaf_java::gameplay_inventory::InventoryLimits;
    use ironleaf_java::play_inventory_request::{InventoryRequest, PredictedStack, damage_hash};
    let root = temp_root()?;
    let mut owner = SharedAlphaOwner::resume(checkpoint_fixture(&root)?)
        .map_err(|e| format!("{:?}", e.error))?;
    let wire = SharedPeerProfile::new(&owner.profile, [201, 202, 203, 204, 205, 206, 207])
        .map_err(|e| format!("{e:?}"))?;
    for index in 0..2 {
        let actor = owner
            .actors
            .view(owner.players[index].actor)
            .map_err(|e| format!("{e:?}"))?;
        let mut peer = SharedPeerProtocol::new(
            wire,
            11 + index as u64,
            actor.inventory,
            owner.players[index].cursor.cursor(),
            InventoryLimits {
                maximum_payload_bytes: 512,
            },
            GameplayLimits {
                maximum_payload_bytes: 64,
            },
        )
        .map_err(|e| format!("{e:?}"))?;
        while peer.pop().is_some() {}
        owner.players[index].peer = Some(peer);
    }
    let a = owner.players[0].identity;
    let b = owner.players[1].identity;
    let ta = owner
        .bindings
        .grant(&owner.actors, a, owner.players[0].actor)
        .map_err(|e| format!("{e:?}"))?;
    let tb = owner
        .bindings
        .grant(&owner.actors, b, owner.players[1].actor)
        .map_err(|e| format!("{e:?}"))?;
    for index in 0..2 {
        let mut sequence = crate::action_sequence::ActionSequence::new();
        sequence
            .stage_action(
                4,
                0,
                BlockPos { x: 0, y: 0, z: 0 },
                7,
                owner.world.revision(),
            )
            .map_err(|e| format!("{e:?}"))?
            .commit();
        owner.players[index].tracking =
            Some(crate::action_tracking::ActionTracking::Legacy(sequence));
    }
    let ledger = owner.ledger;
    let world_revision = owner.world.revision();
    let mut place = InventoryRequest {
        state_id: 0,
        slot: 37,
        button: 0,
        mode: 0,
        changed_slots: 1,
        changed_mask: 1u64 << 37,
        predicted_slots: [None; 46],
        carried: None,
        opaque_components: false,
    };
    place.predicted_slots[37] = Some(PredictedStack {
        item_id: 203,
        count: 2,
        damage_hash: None,
    });
    let placed = peer_test_applied(owner.apply_shared_peer_click(a, ta, 11, &place))?;
    assert_eq!(placed.slots[1].map(|s| s.count()), Some(2));
    assert_eq!(placed.cursor, None);
    assert_eq!((placed.actor_revision, placed.menu_revision), (8, 1));
    assert_eq!(owner.players[0].motion.revision, 8);
    assert_eq!(owner.players[1].motion.revision, 7);
    match owner.players[0].tracking.as_mut().ok_or("tracking A")? {
        crate::action_tracking::ActionTracking::Legacy(sequence) => {
            assert!(sequence.attempt().is_some());
            assert!(matches!(
                sequence.stage_action(
                    5,
                    1,
                    BlockPos { x: 0, y: 0, z: 0 },
                    8,
                    owner.world.revision()
                ),
                Err(crate::action_sequence::SequenceError::RevisionMismatch)
            ));
            assert_eq!(sequence.pending_ack(), Some(4));
        }
        _ => return Err("unexpected tracking mode".into()),
    }
    assert!(
        owner.players[0]
            .peer
            .as_ref()
            .ok_or("peer A")?
            .output_pending()
    );
    assert!(
        !owner.players[1]
            .peer
            .as_ref()
            .ok_or("peer B")?
            .output_pending()
    );
    let before_busy = peer_test_state(&owner)?;
    assert!(matches!(
        owner.apply_shared_peer_click(a, ta, 11, &place),
        Err(SharedPeerTransactionError::Peer(SharedPeerError::Busy))
    ));
    assert!(peer_test_state(&owner)? == before_busy);
    assert!(
        owner.players[0]
            .peer
            .as_mut()
            .ok_or("peer A")?
            .pop()
            .is_some()
    );
    assert!(
        !owner.players[0]
            .peer
            .as_ref()
            .ok_or("peer A")?
            .output_pending()
    );
    let before_stale = peer_test_state(&owner)?;
    assert!(matches!(
        owner.apply_shared_peer_click(a, ta, 12, &place),
        Err(SharedPeerTransactionError::Peer(
            SharedPeerError::StaleGeneration
        ))
    ));
    assert!(peer_test_state(&owner)? == before_stale);
    let pickup = InventoryRequest {
        state_id: 0,
        slot: 36,
        button: 0,
        mode: 0,
        changed_slots: 1,
        changed_mask: 1u64 << 36,
        predicted_slots: [None; 46],
        carried: Some(PredictedStack {
            item_id: 207,
            count: 1,
            damage_hash: Some(damage_hash(2)),
        }),
        opaque_components: false,
    };
    let picked = peer_test_applied(owner.apply_shared_peer_click(b, tb, 12, &pickup))?;
    assert!(picked.slots[0].is_none());
    assert_eq!(
        picked.cursor.and_then(|s| s.wear()).map(|w| w.damage()),
        Some(2)
    );
    assert_eq!((picked.actor_revision, picked.menu_revision), (8, 1));
    assert_eq!(owner.players[0].motion.revision, 8);
    assert_eq!(owner.players[1].motion.revision, 8);
    match owner.players[1].tracking.as_mut().ok_or("tracking B")? {
        crate::action_tracking::ActionTracking::Legacy(sequence) => {
            assert!(sequence.attempt().is_some());
            assert!(matches!(
                sequence.stage_action(
                    5,
                    1,
                    BlockPos { x: 0, y: 0, z: 0 },
                    8,
                    owner.world.revision()
                ),
                Err(crate::action_sequence::SequenceError::RevisionMismatch)
            ));
            assert_eq!(sequence.pending_ack(), Some(4));
        }
        _ => return Err("unexpected tracking mode".into()),
    }
    assert!(
        owner.players[1]
            .peer
            .as_mut()
            .ok_or("peer B")?
            .pop()
            .is_some()
    );
    let noop = InventoryRequest {
        state_id: 1,
        slot: 38,
        button: 0,
        mode: 0,
        changed_slots: 0,
        changed_mask: 0,
        predicted_slots: [None; 46],
        carried: None,
        opaque_components: false,
    };
    peer_test_applied(owner.apply_shared_peer_click(a, ta, 11, &noop))?;
    assert!(
        owner.players[0]
            .peer
            .as_mut()
            .ok_or("peer A")?
            .pop()
            .is_some()
    );
    let before_replay = peer_test_state(&owner)?;
    assert!(matches!(
        owner.apply_shared_peer_click(a, ta, 11, &noop),
        Ok(SharedPeerTransition {
            outcome: SharedPeerOutcome::Refused(SharedPeerError::Replay),
            inventory: None
        })
    ));
    peer_test_resync(owner.players[0].peer.as_mut().ok_or("peer A")?, 3)?;
    assert!(peer_test_state(&owner)? == before_replay);
    let mut opaque = noop;
    opaque.state_id = 3;
    opaque.opaque_components = true;
    assert!(matches!(
        owner.apply_shared_peer_click(a, ta, 11, &opaque),
        Ok(SharedPeerTransition {
            outcome: SharedPeerOutcome::Refused(SharedPeerError::Components),
            inventory: None
        })
    ));
    peer_test_resync(owner.players[0].peer.as_mut().ok_or("peer A")?, 4)?;
    assert!(peer_test_state(&owner)? == before_replay);
    let original_limit = owner.profile.stack_limit;
    owner.profile.stack_limit = original_limit - 1;
    let mismatch = matches!(
        owner.apply_shared_peer_click(a, ta, 11, &noop),
        Err(SharedPeerTransactionError::ProfileMismatch)
    );
    owner.profile.stack_limit = original_limit;
    assert!(mismatch);
    assert!(peer_test_state(&owner)? == before_replay);
    assert_eq!(owner.ledger, ledger);
    assert_eq!(owner.world.revision(), world_revision);
    owner.bindings.revoke(ta).map_err(|e| format!("{e:?}"))?;
    owner.bindings.revoke(tb).map_err(|e| format!("{e:?}"))?;
    assert!(matches!(
        owner.prepare_checkpoint(),
        Err(SharedCheckpointError::ActivePeer)
    ));
    drop(owner);
    remove_fixture(&root)
}

#[test]
fn private_shared_peer_codec_capacity_refuses_before_model_commit() -> Result<(), String> {
    use ironleaf_java::gameplay::GameplayLimits;
    use ironleaf_java::gameplay_inventory::InventoryLimits;
    use ironleaf_java::play_inventory_request::{InventoryRequest, PredictedStack};
    let root = temp_root()?;
    let mut owner = SharedAlphaOwner::resume(checkpoint_fixture(&root)?)
        .map_err(|e| format!("{:?}", e.error))?;
    let profile = SharedPeerProfile::new(&owner.profile, [201, 202, 203, 204, 205, 206, 207])
        .map_err(|e| format!("{e:?}"))?;
    let actor = owner
        .actors
        .view(owner.players[0].actor)
        .map_err(|e| format!("{e:?}"))?;
    let cursor = owner.players[0].cursor.cursor();
    let mut probe = SharedPeerProtocol::new(
        profile,
        31,
        actor.inventory,
        cursor,
        InventoryLimits {
            maximum_payload_bytes: 512,
        },
        GameplayLimits {
            maximum_payload_bytes: 64,
        },
    )
    .map_err(|e| format!("{e:?}"))?;
    let initial_length = probe.pop().ok_or("initial content")?.bytes().len();
    drop(probe);
    let mut bounded = SharedPeerProtocol::new(
        profile,
        31,
        actor.inventory,
        cursor,
        InventoryLimits {
            maximum_payload_bytes: initial_length,
        },
        GameplayLimits {
            maximum_payload_bytes: 64,
        },
    )
    .map_err(|e| format!("{e:?}"))?;
    while bounded.pop().is_some() {}
    owner.players[0].peer = Some(bounded);
    let key = owner.players[0].identity;
    let token = owner
        .bindings
        .grant(&owner.actors, key, owner.players[0].actor)
        .map_err(|e| format!("{e:?}"))?;
    let mut sequence = crate::action_sequence::ActionSequence::new();
    sequence
        .stage_action(
            4,
            0,
            BlockPos { x: 0, y: 0, z: 0 },
            7,
            owner.world.revision(),
        )
        .map_err(|e| format!("{e:?}"))?
        .commit();
    owner.players[0].tracking = Some(crate::action_tracking::ActionTracking::Legacy(sequence));
    let before = peer_test_state(&owner)?;
    let mut request = InventoryRequest {
        state_id: 0,
        slot: 37,
        button: 1,
        mode: 0,
        changed_slots: 1,
        changed_mask: 1u64 << 37,
        predicted_slots: [None; 46],
        carried: Some(PredictedStack {
            item_id: 203,
            count: 1,
            damage_hash: None,
        }),
        opaque_components: false,
    };
    request.predicted_slots[37] = Some(PredictedStack {
        item_id: 203,
        count: 1,
        damage_hash: None,
    });
    assert!(matches!(
        owner.apply_shared_peer_click(key, token, 31, &request),
        Err(SharedPeerTransactionError::Peer(
            SharedPeerError::Publication(_)
        ))
    ));
    assert!(peer_test_state(&owner)? == before);
    assert!(
        !owner.players[0]
            .peer
            .as_ref()
            .ok_or("peer")?
            .output_pending()
    );
    assert_eq!(owner.players[0].motion.revision, 7);
    match owner.players[0].tracking.as_ref().ok_or("tracking")? {
        crate::action_tracking::ActionTracking::Legacy(sequence) => {
            assert!(sequence.attempt().is_some());
            assert_eq!(sequence.pending_ack(), Some(4));
        }
        _ => return Err("unexpected tracking mode".into()),
    }
    owner.bindings.revoke(token).map_err(|e| format!("{e:?}"))?;
    assert!(matches!(
        owner.prepare_checkpoint(),
        Err(SharedCheckpointError::ActivePeer)
    ));
    drop(owner);
    remove_fixture(&root)
}

// Original byte fixture for this test's component-free 26.3 request decoder.
fn peer_test_decode_click(
    state: i32,
    slot: i16,
    button: u8,
    mode: i32,
    changed: &[(i16, Option<(i32, i32)>)],
    carried: Option<(i32, i32)>,
) -> Result<ironleaf_java::play_inventory_request::InventoryRequest, String> {
    fn vi(out: &mut Vec<u8>, value: i32) {
        let (raw, len) = ironleaf_wire::primitive::encode_varint(value);
        out.extend_from_slice(&raw[..len]);
    }
    fn stack(out: &mut Vec<u8>, value: Option<(i32, i32)>) {
        if let Some((id, count)) = value {
            out.push(1);
            vi(out, id);
            vi(out, count);
            vi(out, 0);
            vi(out, 0);
        } else {
            out.push(0);
        }
    }
    let mut raw = Vec::new();
    vi(&mut raw, 0);
    vi(&mut raw, state);
    raw.extend_from_slice(&slot.to_be_bytes());
    raw.push(button);
    vi(&mut raw, mode);
    vi(&mut raw, changed.len() as i32);
    for (slot, value) in changed {
        raw.extend_from_slice(&slot.to_be_bytes());
        stack(&mut raw, *value);
    }
    stack(&mut raw, carried);
    ironleaf_java::play_inventory_request::decode(&raw).map_err(|e| format!("{e:?}"))
}

fn recovery_click_bytes(
    container: i32,
    state: i32,
    slot: i16,
    changed: &[(i16, Option<(i32, i32)>)],
    carried: Option<(i32, i32)>,
) -> Vec<u8> {
    recovery_mode_bytes(container, state, slot, 0, 0, changed, carried)
}
fn recovery_mode_bytes(
    container: i32,
    state: i32,
    slot: i16,
    button: u8,
    mode: i32,
    changed: &[(i16, Option<(i32, i32)>)],
    carried: Option<(i32, i32)>,
) -> Vec<u8> {
    fn vi(out: &mut Vec<u8>, value: i32) {
        let (raw, len) = ironleaf_wire::primitive::encode_varint(value);
        out.extend_from_slice(&raw[..len]);
    }
    fn stack(out: &mut Vec<u8>, value: Option<(i32, i32)>) {
        if let Some((id, count)) = value {
            out.push(1);
            vi(out, id);
            vi(out, count);
            vi(out, 0);
            vi(out, 0);
        } else {
            out.push(0);
        }
    }
    let mut raw = Vec::new();
    vi(&mut raw, container);
    vi(&mut raw, state);
    raw.extend_from_slice(&slot.to_be_bytes());
    raw.push(button);
    vi(&mut raw, mode);
    vi(&mut raw, changed.len() as i32);
    for (slot, value) in changed {
        raw.extend_from_slice(&slot.to_be_bytes());
        stack(&mut raw, *value);
    }
    stack(&mut raw, carried);
    raw
}

#[test]
fn private_decoded_quick_move_hotbar_swap_and_collect_keep_other_player() -> Result<(), String> {
    use ironleaf_java::gameplay::GameplayLimits;
    use ironleaf_java::gameplay_inventory::InventoryLimits;
    let root = temp_root()?;
    let mut owner = SharedAlphaOwner::resume(checkpoint_fixture(&root)?)
        .map_err(|e| format!("{:?}", e.error))?;
    let profile = SharedPeerProfile::new(&owner.profile, [201, 202, 203, 204, 205, 206, 207])
        .map_err(|e| format!("{e:?}"))?;
    for index in 0..2 {
        let actor = owner
            .actors
            .view(owner.players[index].actor)
            .map_err(|e| format!("{e:?}"))?;
        let mut peer = SharedPeerProtocol::new(
            profile,
            41 + index as u64,
            actor.inventory,
            owner.players[index].cursor.cursor(),
            InventoryLimits {
                maximum_payload_bytes: 512,
            },
            GameplayLimits {
                maximum_payload_bytes: 64,
            },
        )
        .map_err(|e| format!("{e:?}"))?;
        while peer.pop().is_some() {}
        owner.players[index].peer = Some(peer);
    }
    let a = owner.players[0].identity;
    let b = owner.players[1].identity;
    let ta = owner
        .bindings
        .grant(&owner.actors, a, owner.players[0].actor)
        .map_err(|e| format!("{e:?}"))?;
    let tb = owner
        .bindings
        .grant(&owner.actors, b, owner.players[1].actor)
        .map_err(|e| format!("{e:?}"))?;
    let other = owner
        .actors
        .view(owner.players[1].actor)
        .map_err(|e| format!("{e:?}"))?
        .inventory
        .clone();
    let ledger = owner.ledger;
    let world = owner.world.revision();
    let cases = [
        peer_test_decode_click(0, 37, 0, 0, &[(37, Some((203, 2)))], None)?,
        peer_test_decode_click(1, 37, 0, 1, &[(37, None), (9, Some((203, 2)))], None)?,
        peer_test_decode_click(2, 9, 2, 2, &[(9, None), (38, Some((203, 2)))], None)?,
        peer_test_decode_click(3, 38, 1, 0, &[(38, Some((203, 1)))], Some((203, 1)))?,
        peer_test_decode_click(4, 39, 0, 6, &[(38, None)], Some((203, 2)))?,
    ];
    for (index, request) in cases.iter().enumerate() {
        let result = peer_test_applied(owner.apply_shared_peer_click(a, ta, 41, request))?;
        let total: u32 = result
            .slots
            .iter()
            .flatten()
            .filter(|s| s.item().0 == 103)
            .map(|s| s.count())
            .sum::<u32>()
            + result
                .cursor
                .filter(|s| s.item().0 == 103)
                .map_or(0, |s| s.count());
        assert_eq!(total, 2);
        assert_eq!(result.actor_revision, 8 + index as u64);
        assert_eq!(owner.players[0].motion.revision, result.actor_revision);
        assert!(
            owner.players[0]
                .peer
                .as_mut()
                .ok_or("peer A")?
                .pop()
                .is_some()
        );
        assert!(
            !owner.players[1]
                .peer
                .as_ref()
                .ok_or("peer B")?
                .output_pending()
        );
        assert_eq!(owner.players[1].motion.revision, 7);
        assert_eq!(
            owner
                .actors
                .view(owner.players[1].actor)
                .map_err(|e| format!("{e:?}"))?
                .inventory,
            &other
        );
        assert_eq!(owner.ledger, ledger);
        assert_eq!(owner.world.revision(), world);
    }
    assert_eq!(owner.players[0].cursor.cursor().map(|s| s.count()), Some(2));
    owner.bindings.revoke(ta).map_err(|e| format!("{e:?}"))?;
    owner.bindings.revoke(tb).map_err(|e| format!("{e:?}"))?;
    assert!(matches!(
        owner.prepare_checkpoint(),
        Err(SharedCheckpointError::ActivePeer)
    ));
    drop(owner);
    remove_fixture(&root)
}

#[test]
fn private_decoded_drag_stages_then_distributes_without_touching_other_player() -> Result<(), String>
{
    use ironleaf_java::gameplay::GameplayLimits;
    use ironleaf_java::gameplay_inventory::InventoryLimits;
    let root = temp_root()?;
    let mut owner = SharedAlphaOwner::resume(checkpoint_fixture(&root)?)
        .map_err(|e| format!("{:?}", e.error))?;
    let profile = SharedPeerProfile::new(&owner.profile, [201, 202, 203, 204, 205, 206, 207])
        .map_err(|e| format!("{e:?}"))?;
    for index in 0..2 {
        let actor = owner
            .actors
            .view(owner.players[index].actor)
            .map_err(|e| format!("{e:?}"))?;
        let mut peer = SharedPeerProtocol::new(
            profile,
            51 + index as u64,
            actor.inventory,
            owner.players[index].cursor.cursor(),
            InventoryLimits {
                maximum_payload_bytes: 512,
            },
            GameplayLimits {
                maximum_payload_bytes: 64,
            },
        )
        .map_err(|e| format!("{e:?}"))?;
        while peer.pop().is_some() {}
        owner.players[index].peer = Some(peer);
    }
    let a = owner.players[0].identity;
    let b = owner.players[1].identity;
    let ta = owner
        .bindings
        .grant(&owner.actors, a, owner.players[0].actor)
        .map_err(|e| format!("{e:?}"))?;
    let tb = owner
        .bindings
        .grant(&owner.actors, b, owner.players[1].actor)
        .map_err(|e| format!("{e:?}"))?;
    let before = peer_test_state(&owner)?;
    for (request, expected) in [
        (
            peer_test_decode_click(0, -999, 0, 5, &[], Some((203, 2)))?,
            0,
        ),
        (peer_test_decode_click(0, 37, 1, 5, &[], Some((203, 2)))?, 1),
        (peer_test_decode_click(0, 38, 1, 5, &[], Some((203, 2)))?, 2),
    ] {
        assert!(
            matches!(owner.apply_shared_peer_click(a, ta, 51, &request), Ok(SharedPeerTransition { outcome: SharedPeerOutcome::DragCollected(n), inventory: None }) if n == expected)
        );
        assert_eq!(peer_test_state(&owner)?, before);
        assert!(
            owner.players[0]
                .peer
                .as_ref()
                .ok_or("peer A")?
                .drag_active()
        );
        assert!(
            !owner.players[1]
                .peer
                .as_ref()
                .ok_or("peer B")?
                .drag_active()
        );
        if expected == 0 {
            let drop_request = peer_test_decode_click(0, 36, 0, 4, &[(36, None)], None)?;
            assert!(matches!(
                owner.synthetic_drop_to_subscribers(b, tb, 52, Some((a, ta, 51)), &drop_request),
                Err(SharedDropError::MiningOwnerUnavailable)
            ));
            assert!(
                owner.players[0]
                    .peer
                    .as_ref()
                    .ok_or("peer A")?
                    .drag_active()
            );
            assert!(
                !owner.players[1]
                    .peer
                    .as_ref()
                    .ok_or("peer B")?
                    .drag_active()
            );
            assert_eq!(peer_test_state(&owner)?, before);
        }
    }
    let finish = peer_test_decode_click(
        0,
        -999,
        2,
        5,
        &[(37, Some((203, 1))), (38, Some((203, 1)))],
        None,
    )?;
    let applied = peer_test_applied(owner.apply_shared_peer_click(a, ta, 51, &finish))?;
    assert_eq!(applied.slots[1].map(|s| s.count()), Some(1));
    assert_eq!(applied.slots[2].map(|s| s.count()), Some(1));
    assert_eq!(applied.cursor, None);
    assert_eq!((applied.actor_revision, applied.menu_revision), (8, 1));
    assert_eq!(owner.players[0].motion.revision, 8);
    assert_eq!(owner.players[1].motion.revision, 7);
    assert!(
        !owner.players[0]
            .peer
            .as_ref()
            .ok_or("peer A")?
            .drag_active()
    );
    assert!(
        owner.players[0]
            .peer
            .as_mut()
            .ok_or("peer A")?
            .pop()
            .is_some()
    );
    assert!(
        !owner.players[1]
            .peer
            .as_ref()
            .ok_or("peer B")?
            .output_pending()
    );
    owner.bindings.revoke(ta).map_err(|e| format!("{e:?}"))?;
    owner.bindings.revoke(tb).map_err(|e| format!("{e:?}"))?;
    assert!(matches!(
        owner.prepare_checkpoint(),
        Err(SharedCheckpointError::ActivePeer)
    ));
    drop(owner);
    remove_fixture(&root)
}

#[test]
fn private_shared_close_busy_then_returns_cursor_without_touching_other_peer() -> Result<(), String>
{
    use ironleaf_java::gameplay::GameplayLimits;
    use ironleaf_java::gameplay_inventory::InventoryLimits;
    let root = temp_root()?;
    let mut owner = SharedAlphaOwner::resume(checkpoint_fixture(&root)?)
        .map_err(|e| format!("{:?}", e.error))?;
    let profile = SharedPeerProfile::new(&owner.profile, [201, 202, 203, 204, 205, 206, 207])
        .map_err(|e| format!("{e:?}"))?;
    for index in 0..2 {
        let actor = owner
            .actors
            .view(owner.players[index].actor)
            .map_err(|e| format!("{e:?}"))?;
        let peer = SharedPeerProtocol::new(
            profile,
            61 + index as u64,
            actor.inventory,
            owner.players[index].cursor.cursor(),
            InventoryLimits {
                maximum_payload_bytes: 512,
            },
            GameplayLimits {
                maximum_payload_bytes: 64,
            },
        )
        .map_err(|e| format!("{e:?}"))?;
        owner.players[index].peer = Some(peer);
    }
    let a = owner.players[0].identity;
    let b = owner.players[1].identity;
    let ta = owner
        .bindings
        .grant(&owner.actors, a, owner.players[0].actor)
        .map_err(|e| format!("{e:?}"))?;
    let tb = owner
        .bindings
        .grant(&owner.actors, b, owner.players[1].actor)
        .map_err(|e| format!("{e:?}"))?;
    let before = peer_test_state(&owner)?;
    assert!(matches!(
        owner.apply_shared_peer_close(a, ta, 61),
        Err(SharedPeerTransactionError::Peer(SharedPeerError::Busy))
    ));
    assert_eq!(peer_test_state(&owner)?, before);
    while owner.players[0]
        .peer
        .as_mut()
        .ok_or("peer A")?
        .pop()
        .is_some()
    {}
    let other = owner
        .actors
        .view(owner.players[1].actor)
        .map_err(|e| format!("{e:?}"))?
        .inventory
        .clone();
    let ledger = owner.ledger;
    let world = owner.world.revision();
    let closed = owner
        .apply_shared_peer_close(a, ta, 61)
        .map_err(|e| format!("{e:?}"))?;
    assert_eq!(closed.cursor, None);
    assert_eq!(
        closed
            .slots
            .iter()
            .flatten()
            .filter(|s| s.item().0 == 103)
            .map(|s| s.count())
            .sum::<u32>(),
        2
    );
    assert_eq!((closed.actor_revision, closed.menu_revision), (8, 1));
    assert_eq!(owner.players[0].motion.revision, 8);
    assert_eq!(owner.players[1].motion.revision, 7);
    assert_eq!(
        owner
            .actors
            .view(owner.players[1].actor)
            .map_err(|e| format!("{e:?}"))?
            .inventory,
        &other
    );
    assert!(
        owner.players[0]
            .peer
            .as_mut()
            .ok_or("peer A")?
            .pop()
            .is_some()
    );
    assert!(
        owner.players[1]
            .peer
            .as_ref()
            .ok_or("peer B")?
            .output_pending()
    );
    assert_eq!(owner.ledger, ledger);
    assert_eq!(owner.world.revision(), world);
    owner.bindings.revoke(ta).map_err(|e| format!("{e:?}"))?;
    owner.bindings.revoke(tb).map_err(|e| format!("{e:?}"))?;
    assert!(matches!(
        owner.prepare_checkpoint(),
        Err(SharedCheckpointError::ActivePeer)
    ));
    drop(owner);
    remove_fixture(&root)
}

#[test]
fn private_unsupported_and_post_close_stale_requests_resync_authoritative_inventory()
-> Result<(), String> {
    use ironleaf_java::gameplay::GameplayLimits;
    use ironleaf_java::gameplay_inventory::{
        InventoryLimits, InventoryPayload, decode_inventory_payload,
    };
    fn resync(
        peer: &mut SharedPeerProtocol,
        state: i32,
        slot37: Option<(i32, u8)>,
        cursor: Option<(i32, u8)>,
    ) -> Result<(), String> {
        let packet = peer.pop().ok_or("missing authoritative content")?;
        let decoded = decode_inventory_payload(
            packet.id(),
            packet.bytes(),
            InventoryLimits {
                maximum_payload_bytes: 512,
            },
        )
        .map_err(|e| format!("{e:?}"))?;
        let InventoryPayload::Content(content) = decoded else {
            return Err("unexpected packet".into());
        };
        assert_eq!(content.state_id, state);
        assert_eq!(content.slots[37].map(|s| (s.item_id, s.count)), slot37);
        assert_eq!(content.carried.map(|s| (s.item_id, s.count)), cursor);
        assert!(peer.pop().is_none());
        Ok(())
    }
    let root = temp_root()?;
    let mut owner = SharedAlphaOwner::resume(checkpoint_fixture(&root)?)
        .map_err(|e| format!("{:?}", e.error))?;
    let profile = SharedPeerProfile::new(&owner.profile, [201, 202, 203, 204, 205, 206, 207])
        .map_err(|e| format!("{e:?}"))?;
    for index in 0..2 {
        let actor = owner
            .actors
            .view(owner.players[index].actor)
            .map_err(|e| format!("{e:?}"))?;
        let mut peer = SharedPeerProtocol::new(
            profile,
            71 + index as u64,
            actor.inventory,
            owner.players[index].cursor.cursor(),
            InventoryLimits {
                maximum_payload_bytes: 512,
            },
            GameplayLimits {
                maximum_payload_bytes: 64,
            },
        )
        .map_err(|e| format!("{e:?}"))?;
        while peer.pop().is_some() {}
        owner.players[index].peer = Some(peer);
    }
    let a = owner.players[0].identity;
    let b = owner.players[1].identity;
    let ta = owner
        .bindings
        .grant(&owner.actors, a, owner.players[0].actor)
        .map_err(|e| format!("{e:?}"))?;
    let tb = owner
        .bindings
        .grant(&owner.actors, b, owner.players[1].actor)
        .map_err(|e| format!("{e:?}"))?;
    let before = peer_test_state(&owner)?;
    let slot = peer_test_decode_click(0, 1, 0, 0, &[], Some((203, 2)))?;
    assert!(matches!(
        owner.apply_shared_peer_click(a, ta, 71, &slot),
        Ok(SharedPeerTransition {
            outcome: SharedPeerOutcome::Refused(SharedPeerError::UnsupportedSlot),
            inventory: None
        })
    ));
    resync(
        owner.players[0].peer.as_mut().ok_or("peer A")?,
        1,
        None,
        Some((203, 2)),
    )?;
    assert_eq!(peer_test_state(&owner)?, before);
    let mode = peer_test_decode_click(1, 37, 0, 3, &[], Some((203, 2)))?;
    assert!(matches!(
        owner.apply_shared_peer_click(a, ta, 71, &mode),
        Ok(SharedPeerTransition {
            outcome: SharedPeerOutcome::Refused(SharedPeerError::UnsupportedMode),
            inventory: None
        })
    ));
    resync(
        owner.players[0].peer.as_mut().ok_or("peer A")?,
        2,
        None,
        Some((203, 2)),
    )?;
    assert_eq!(peer_test_state(&owner)?, before);
    let place = peer_test_decode_click(2, 37, 0, 0, &[(37, Some((203, 2)))], None)?;
    peer_test_applied(owner.apply_shared_peer_click(a, ta, 71, &place))?;
    assert!(
        owner.players[0]
            .peer
            .as_mut()
            .ok_or("peer A")?
            .pop()
            .is_some()
    );
    owner
        .apply_shared_peer_close(a, ta, 71)
        .map_err(|e| format!("{e:?}"))?;
    resync(
        owner.players[0].peer.as_mut().ok_or("peer A")?,
        4,
        Some((203, 2)),
        None,
    )?;
    let after_close = peer_test_state(&owner)?;
    assert!(matches!(
        owner.apply_shared_peer_click(a, ta, 71, &place),
        Ok(SharedPeerTransition {
            outcome: SharedPeerOutcome::Refused(SharedPeerError::UnknownState),
            inventory: None
        })
    ));
    resync(
        owner.players[0].peer.as_mut().ok_or("peer A")?,
        5,
        Some((203, 2)),
        None,
    )?;
    assert_eq!(peer_test_state(&owner)?, after_close);
    assert_eq!(owner.players[1].motion.revision, 7);
    assert!(
        !owner.players[1]
            .peer
            .as_ref()
            .ok_or("peer B")?
            .output_pending()
    );
    owner.bindings.revoke(ta).map_err(|e| format!("{e:?}"))?;
    owner.bindings.revoke(tb).map_err(|e| format!("{e:?}"))?;
    assert!(matches!(
        owner.prepare_checkpoint(),
        Err(SharedCheckpointError::ActivePeer)
    ));
    drop(owner);
    remove_fixture(&root)
}

#[test]
fn private_shared_drop_preview_preserves_live_custody_when_discarded() -> Result<(), String> {
    use ironleaf_sim::inventory::InventorySource;
    let root = temp_root()?;
    let mut owner = SharedAlphaOwner::resume(checkpoint_fixture(&root)?)
        .map_err(|e| format!("{:?}", e.error))?;
    let player = owner.players[0].identity;
    let binding = owner
        .bindings
        .grant(&owner.actors, player, owner.players[0].actor)
        .map_err(|e| format!("{e:?}"))?;
    let before = peer_test_state(&owner)?;
    let stack = owner.players[0]
        .cursor
        .cursor()
        .ok_or("missing fixture cursor")?;
    {
        let candidate = owner
            .prepare_shared_drop(player, binding, InventorySource::Cursor, stack, 1)
            .map_err(|e| format!("{e:?}"))?;
        assert_eq!(candidate.extraction.removed().count(), 1);
        assert_eq!(candidate.extraction.cursor().map(|s| s.count()), Some(1));
        assert_eq!(candidate.item.stack.count(), 1);
        assert_eq!(
            candidate.next_ground.entries.last().map(|item| item.id),
            Some(candidate.item.id)
        );
        assert_eq!(
            candidate.next_ledger.revision,
            candidate.ledger.revision + 1
        );
    }
    assert_eq!(peer_test_state(&owner)?, before);
    owner
        .bindings
        .revoke(binding)
        .map_err(|e| format!("{e:?}"))?;
    drop(owner);
    remove_fixture(&root)
}

#[test]
fn private_shared_drop_preserves_worn_tool_and_refuses_bad_extraction() -> Result<(), String> {
    use ironleaf_sim::inventory::InventorySource;
    let root = temp_root()?;
    let mut owner = SharedAlphaOwner::resume(checkpoint_fixture(&root)?)
        .map_err(|e| format!("{:?}", e.error))?;
    let player = owner.players[1].identity;
    let handle = owner.players[1].actor;
    let binding = owner
        .bindings
        .grant(&owner.actors, player, handle)
        .map_err(|e| format!("{e:?}"))?;
    let stack = owner
        .actors
        .view(handle)
        .map_err(|e| format!("{e:?}"))?
        .inventory
        .slots()[0]
        .ok_or("missing fixture tool")?;
    let before = peer_test_state(&owner)?;
    assert!(
        owner
            .prepare_shared_drop(player, binding, InventorySource::Slot(0), stack, 2)
            .is_err()
    );
    assert_eq!(peer_test_state(&owner)?, before);
    {
        let candidate = owner
            .prepare_shared_drop(player, binding, InventorySource::Slot(0), stack, 1)
            .map_err(|e| format!("{e:?}"))?;
        assert_eq!(candidate.item.stack.wear(), stack.wear());
        assert_eq!(
            candidate
                .next_ground
                .entries
                .last()
                .and_then(|v| v.stack.wear)
                .map(|v| (v.damage, v.maximum)),
            Some((2, 19))
        );
        assert_eq!(candidate.next_ledger.tools, candidate.ledger.tools);
    }
    assert_eq!(peer_test_state(&owner)?, before);
    owner
        .bindings
        .revoke(binding)
        .map_err(|e| format!("{e:?}"))?;
    drop(owner);
    remove_fixture(&root)
}

#[test]
fn synthetic_two_recipient_drop_preserves_custody_when_mining_owner_missing() -> Result<(), String>
{
    use ironleaf_java::gameplay::GameplayLimits;
    use ironleaf_java::gameplay_inventory::InventoryLimits;
    use ironleaf_java::play_inventory_request::InventoryRequest;
    let root = temp_root()?;
    let mut owner = SharedAlphaOwner::resume(checkpoint_fixture(&root)?)
        .map_err(|e| format!("{:?}", e.error))?;
    let profile = SharedPeerProfile::new(&owner.profile, [201, 202, 203, 204, 205, 206, 207])
        .map_err(|e| format!("{e:?}"))?;
    for index in 0..2 {
        let actor = owner
            .actors
            .view(owner.players[index].actor)
            .map_err(|e| format!("{e:?}"))?;
        let mut peer = SharedPeerProtocol::new(
            profile,
            81 + index as u64,
            actor.inventory,
            owner.players[index].cursor.cursor(),
            InventoryLimits {
                maximum_payload_bytes: 512,
            },
            GameplayLimits {
                maximum_payload_bytes: 64,
            },
        )
        .map_err(|e| format!("{e:?}"))?;
        if index == 1 {
            while peer.pop().is_some() {}
        }
        owner.players[index].peer = Some(peer);
    }
    let keys = [owner.players[0].identity, owner.players[1].identity];
    let tokens = [
        owner
            .bindings
            .grant(&owner.actors, keys[0], owner.players[0].actor)
            .map_err(|e| format!("{e:?}"))?,
        owner
            .bindings
            .grant(&owner.actors, keys[1], owner.players[1].actor)
            .map_err(|e| format!("{e:?}"))?,
    ];
    let request = InventoryRequest {
        state_id: 0,
        slot: 36,
        button: 0,
        mode: 4,
        changed_slots: 1,
        changed_mask: 1u64 << 36,
        predicted_slots: [None; 46],
        carried: None,
        opaque_components: false,
    };
    let before = peer_test_state(&owner)?;
    assert!(matches!(
        owner.synthetic_drop_to_subscribers(
            keys[1],
            tokens[1],
            82,
            Some((keys[0], tokens[0], 81)),
            &request
        ),
        Err(SharedDropError::Peer(SharedPeerError::Busy))
    ));
    assert_eq!(peer_test_state(&owner)?, before);
    while owner.players[0]
        .peer
        .as_mut()
        .ok_or("peer")?
        .pop()
        .is_some()
    {}
    let before_refusal = peer_test_state(&owner)?;
    assert!(matches!(
        owner.synthetic_drop_to_subscribers(
            keys[1],
            tokens[1],
            82,
            Some((keys[0], tokens[0], 81)),
            &request
        ),
        Err(SharedDropError::MiningOwnerUnavailable)
    ));
    assert_eq!(peer_test_state(&owner)?, before_refusal);
    assert!(
        owner.players[0]
            .peer
            .as_mut()
            .ok_or("peer")?
            .pop()
            .is_none()
    );
    assert!(
        owner.players[1]
            .peer
            .as_mut()
            .ok_or("peer")?
            .pop()
            .is_none()
    );
    let drag = peer_test_decode_click(0, -999, 0, 5, &[], Some((203, 2)))?;
    assert!(matches!(
        owner.apply_shared_peer_click(keys[0], tokens[0], 81, &drag),
        Ok(SharedPeerTransition {
            outcome: SharedPeerOutcome::DragCollected(0),
            inventory: None
        })
    ));
    assert!(owner.players[0].peer.as_ref().ok_or("peer")?.drag_active());
    // Synthetic fixture installs the actual original sequence type directly;
    // no production admission or profile authority is implied.
    let mut sequence = crate::action_sequence::ActionSequence::new();
    sequence
        .stage_action(
            9,
            0,
            BlockPos { x: 0, y: 0, z: 0 },
            7,
            owner.world.revision(),
        )
        .map_err(|e| format!("{e:?}"))?
        .commit();
    assert!(sequence.attempt().is_some());
    owner.players[1].tracking = Some(crate::action_tracking::ActionTracking::Legacy(sequence));
    assert!(matches!(
        owner.synthetic_select(keys[1], tokens[1], 81, 3),
        Err(SharedPeerTransactionError::Peer(
            SharedPeerError::StaleGeneration
        ))
    ));
    assert!(matches!(
        owner.synthetic_select(keys[1], tokens[1], 82, 9),
        Err(SharedPeerTransactionError::Peer(SharedPeerError::Mapping))
    ));
    assert_eq!(owner.players[1].selected, 0);
    assert!(
        !owner.players[1]
            .peer
            .as_ref()
            .ok_or("peer")?
            .output_pending()
    );
    owner
        .synthetic_select(keys[1], tokens[1], 82, 3)
        .map_err(|e| format!("{e:?}"))?;
    assert_eq!(owner.players[1].selected, 3);
    let selection = owner.players[1]
        .peer
        .as_mut()
        .ok_or("peer")?
        .pop()
        .ok_or("missing selection echo")?;
    assert!(matches!(
        ironleaf_java::gameplay_inventory::decode_inventory_payload(
            selection.id(),
            selection.bytes(),
            InventoryLimits {
                maximum_payload_bytes: 512
            }
        )
        .map_err(|e| format!("{e:?}"))?,
        ironleaf_java::gameplay_inventory::InventoryPayload::Selected(3)
    ));
    match owner.players[1].tracking.as_ref().ok_or("tracking")? {
        crate::action_tracking::ActionTracking::Legacy(sequence) => {
            assert!(sequence.attempt().is_some())
        }
        _ => return Err("unexpected tracking mode".into()),
    }
    owner
        .synthetic_drop_to_subscribers(
            keys[1],
            tokens[1],
            82,
            Some((keys[0], tokens[0], 81)),
            &request,
        )
        .map_err(|e| format!("{e:?}"))?;
    assert!(!owner.players[0].peer.as_ref().ok_or("peer")?.drag_active());
    match owner.players[1]
        .tracking
        .as_ref()
        .ok_or("missing tracking")?
    {
        crate::action_tracking::ActionTracking::Legacy(sequence) => {
            assert_eq!(sequence.attempt(), None);
            assert_eq!(sequence.pending_ack(), Some(9));
            assert_eq!(sequence.last_sequence(), Some(9));
        }
        _ => return Err("unexpected tracking mode".into()),
    }
    let mut count = [0, 0];
    for (index, total) in count.iter_mut().enumerate() {
        while let Some(packet) = owner.players[index].peer.as_mut().ok_or("peer")?.pop() {
            if index == 1 && *total == 0 {
                match ironleaf_java::gameplay_inventory::decode_inventory_payload(
                    packet.id(),
                    packet.bytes(),
                    InventoryLimits {
                        maximum_payload_bytes: 512,
                    },
                )
                .map_err(|e| format!("{e:?}"))?
                {
                    ironleaf_java::gameplay_inventory::InventoryPayload::Content(content) => {
                        assert_eq!(content.state_id, 1);
                        assert_eq!(content.slots[36], None);
                    }
                    _ => return Err("expected drop inventory".into()),
                }
            }
            *total += 1;
        }
    }
    assert_eq!(count, [4, 5]);
    validate_shared_alpha_record(
        &owner.snapshot().map_err(|e| format!("{e:?}"))?,
        checkpoint_limits(),
    )
    .map_err(|e| format!("{e:?}"))?;
    for token in tokens {
        owner.bindings.revoke(token).map_err(|e| format!("{e:?}"))?;
    }
    drop(owner);
    remove_fixture(&root)
}

#[test]
fn synthetic_held_cursor_drop_only_resyncs_initiator() -> Result<(), String> {
    use ironleaf_java::gameplay::GameplayLimits;
    use ironleaf_java::gameplay_inventory::InventoryLimits;
    use ironleaf_java::play_inventory_request::{InventoryRequest, PredictedStack};
    let root = temp_root()?;
    let mut owner = SharedAlphaOwner::resume(checkpoint_fixture(&root)?)
        .map_err(|e| format!("{:?}", e.error))?;
    let profile = SharedPeerProfile::new(&owner.profile, [201, 202, 203, 204, 205, 206, 207])
        .map_err(|e| format!("{e:?}"))?;
    for index in 0..2 {
        let actor = owner
            .actors
            .view(owner.players[index].actor)
            .map_err(|e| format!("{e:?}"))?;
        let mut peer = SharedPeerProtocol::new(
            profile,
            91 + index as u64,
            actor.inventory,
            owner.players[index].cursor.cursor(),
            InventoryLimits {
                maximum_payload_bytes: 512,
            },
            GameplayLimits {
                maximum_payload_bytes: 64,
            },
        )
        .map_err(|e| format!("{e:?}"))?;
        while peer.pop().is_some() {}
        owner.players[index].peer = Some(peer);
    }
    let keys = [owner.players[0].identity, owner.players[1].identity];
    let tokens = [
        owner
            .bindings
            .grant(&owner.actors, keys[0], owner.players[0].actor)
            .map_err(|e| format!("{e:?}"))?,
        owner
            .bindings
            .grant(&owner.actors, keys[1], owner.players[1].actor)
            .map_err(|e| format!("{e:?}"))?,
    ];
    let request = InventoryRequest {
        state_id: 0,
        slot: 36,
        button: 0,
        mode: 4,
        changed_slots: 0,
        changed_mask: 0,
        predicted_slots: [None; 46],
        carried: Some(PredictedStack {
            item_id: 203,
            count: 2,
            damage_hash: None,
        }),
        opaque_components: false,
    };
    let before = peer_test_state(&owner)?;
    let cursor_drop = InventoryRequest {
        slot: -999,
        button: 1,
        mode: 0,
        carried: Some(PredictedStack {
            item_id: 203,
            count: 1,
            damage_hash: None,
        }),
        ..request
    };
    assert!(matches!(
        owner.synthetic_drop_to_subscribers(
            keys[0],
            tokens[0],
            91,
            Some((keys[1], tokens[1], 92)),
            &cursor_drop
        ),
        Err(SharedDropError::MiningOwnerUnavailable)
    ));
    assert_eq!(peer_test_state(&owner)?, before);
    owner
        .synthetic_drop_to_subscribers(
            keys[0],
            tokens[0],
            91,
            Some((keys[1], tokens[1], 92)),
            &request,
        )
        .map_err(|e| format!("{e:?}"))?;
    let packet = owner.players[0]
        .peer
        .as_mut()
        .ok_or("peer")?
        .pop()
        .ok_or("missing zero-drop content")?;
    match ironleaf_java::gameplay_inventory::decode_inventory_payload(
        packet.id(),
        packet.bytes(),
        InventoryLimits {
            maximum_payload_bytes: 512,
        },
    )
    .map_err(|e| format!("{e:?}"))?
    {
        ironleaf_java::gameplay_inventory::InventoryPayload::Content(content) => {
            assert_eq!(content.state_id, 1);
            assert_eq!(
                content.carried.map(|s| (s.item_id, s.count)),
                Some((203, 2))
            );
        }
        _ => return Err("expected zero-drop content".into()),
    }
    assert!(
        owner.players[0]
            .peer
            .as_mut()
            .ok_or("peer")?
            .pop()
            .is_none()
    );
    assert!(
        owner.players[1]
            .peer
            .as_mut()
            .ok_or("peer")?
            .pop()
            .is_none()
    );
    assert_eq!(peer_test_state(&owner)?, before);
    assert!(matches!(
        owner.synthetic_drop_to_subscribers(
            keys[0],
            tokens[0],
            91,
            Some((keys[1], tokens[1], 92)),
            &request
        ),
        Err(SharedDropError::Peer(SharedPeerError::Replay))
    ));
    let correction = owner.players[0]
        .peer
        .as_mut()
        .ok_or("peer")?
        .pop()
        .ok_or("missing replay correction")?;
    match ironleaf_java::gameplay_inventory::decode_inventory_payload(
        correction.id(),
        correction.bytes(),
        InventoryLimits {
            maximum_payload_bytes: 512,
        },
    )
    .map_err(|e| format!("{e:?}"))?
    {
        ironleaf_java::gameplay_inventory::InventoryPayload::Content(content) => {
            assert_eq!(content.state_id, 2)
        }
        _ => return Err("expected replay correction".into()),
    }
    assert!(
        owner.players[1]
            .peer
            .as_mut()
            .ok_or("peer")?
            .pop()
            .is_none()
    );
    assert_eq!(peer_test_state(&owner)?, before);
    let invalid = InventoryRequest {
        state_id: 2,
        button: -1,
        ..request
    };
    assert!(matches!(
        owner.synthetic_drop_to_subscribers(
            keys[0],
            tokens[0],
            91,
            Some((keys[1], tokens[1], 92)),
            &invalid
        ),
        Err(SharedDropError::Peer(SharedPeerError::UnsupportedMode))
    ));
    let correction = owner.players[0]
        .peer
        .as_mut()
        .ok_or("peer")?
        .pop()
        .ok_or("missing invalid-button correction")?;
    match ironleaf_java::gameplay_inventory::decode_inventory_payload(
        correction.id(),
        correction.bytes(),
        InventoryLimits {
            maximum_payload_bytes: 512,
        },
    )
    .map_err(|e| format!("{e:?}"))?
    {
        ironleaf_java::gameplay_inventory::InventoryPayload::Content(content) => {
            assert_eq!(content.state_id, 3)
        }
        _ => return Err("expected invalid-button correction".into()),
    }
    assert!(
        owner.players[1]
            .peer
            .as_mut()
            .ok_or("peer")?
            .pop()
            .is_none()
    );
    assert_eq!(peer_test_state(&owner)?, before);
    for token in tokens {
        owner.bindings.revoke(token).map_err(|e| format!("{e:?}"))?;
    }
    drop(owner);
    remove_fixture(&root)
}

#[test]
fn shared_motion_read_reuses_validated_retained_projection_without_advancing() -> Result<(), String>
{
    let root = temp_root()?;
    let owner = SharedAlphaOwner::resume(checkpoint_fixture(&root)?)
        .map_err(|e| format!("{:?}", e.error))?;
    let before = peer_test_state(&owner)?;
    let key = owner.players[0].identity;
    let motion = owner
        .retained_player_motion(key)
        .map_err(|e| format!("{e:?}"))?
        .ok_or("missing motion")?;
    assert_eq!(motion.position, [0.5, 1.0, 0.5]);
    assert_eq!(motion.vertical_velocity, 0.0);
    assert!(motion.grounded);
    assert_eq!(motion.jump_delay, 0);
    assert!(matches!(
        owner.retained_player_motion(HostPlayerKey([255; 16])),
        Err(SharedMotionReadError::UnknownPlayer)
    ));
    assert_eq!(peer_test_state(&owner)?, before);
    drop(owner);
    remove_fixture(&root)
}

#[test]
fn pending_association_is_local_rollback_safe_and_stale_checked() -> Result<(), String> {
    use super::shared_association::AssociationError;
    let root = temp_root()?;
    let mut owner = SharedAlphaOwner::resume(checkpoint_fixture(&root)?)
        .map_err(|e| format!("{:?}", e.error))?;
    let keys = [owner.players[0].identity, owner.players[1].identity];
    let before = peer_test_state(&owner)?;
    {
        let _pending = owner
            .prepare_association(keys[0], 3)
            .map_err(|e| format!("{e:?}"))?;
    }
    assert_eq!(peer_test_state(&owner)?, before);
    assert!(owner.bindings.lookup(keys[0]).is_none());
    assert_eq!(
        (owner.association_generation, owner.subscriber_generation),
        (0, 0)
    );
    assert!(matches!(
        owner.prepare_association(HostPlayerKey([255; 16]), 3),
        Err(AssociationError::UnknownResident)
    ));
    assert!(matches!(
        owner.prepare_association(keys[0], 0),
        Err(AssociationError::EntityIdentity)
    ));
    let first = owner
        .prepare_association(keys[0], 3)
        .map_err(|e| format!("{e:?}"))?
        .commit()
        .map_err(|e| format!("{e:?}"))?;
    owner
        .check_association(&first)
        .map_err(|e| format!("{e:?}"))?;
    let other_root = temp_root()?;
    let other_owner = SharedAlphaOwner::resume(checkpoint_fixture(&other_root)?)
        .map_err(|e| format!("{:?}", e.error))?;
    assert!(matches!(
        other_owner.check_association(&first),
        Err(AssociationError::Stale)
    ));
    drop(other_owner);
    remove_fixture(&other_root)?;
    assert!(matches!(
        owner.prepare_association(keys[0], 4),
        Err(AssociationError::AlreadyAssociated)
    ));
    assert!(matches!(
        owner.prepare_association(keys[1], 3),
        Err(AssociationError::EntityIdentity)
    ));
    assert!(matches!(
        owner.prepare_checkpoint(),
        Err(SharedCheckpointError::ActiveBinding)
    ));
    let profile = SharedPeerProfile::new(&owner.profile, [201, 202, 203, 204, 205, 206, 207])
        .map_err(|e| format!("{e:?}"))?;
    let actor = owner
        .actors
        .view(owner.players[0].actor)
        .map_err(|e| format!("{e:?}"))?;
    let peer = SharedPeerProtocol::new(
        profile,
        101,
        actor.inventory,
        owner.players[0].cursor.cursor(),
        ironleaf_java::gameplay_inventory::InventoryLimits {
            maximum_payload_bytes: 512,
        },
        ironleaf_java::gameplay::GameplayLimits {
            maximum_payload_bytes: 64,
        },
    )
    .map_err(|e| format!("{e:?}"))?;
    owner.players[0].peer = Some(peer);
    let mut first = Some(first);
    assert!(matches!(
        owner.rollback_unpublished(&mut first),
        Err(AssociationError::ResidentUnavailable)
    ));
    owner
        .check_association(first.as_ref().ok_or("lost first handle")?)
        .map_err(|e| format!("{e:?}"))?;
    assert!(
        owner.players[0]
            .peer
            .as_ref()
            .ok_or("peer")?
            .output_pending()
    );
    // Synthetic fixture only: no real transport was created or released.
    owner.players[0].peer = None;
    let mut stale = Some(
        first
            .as_ref()
            .ok_or("lost first handle")?
            .duplicate_for_stale_test(),
    );
    owner
        .rollback_unpublished(&mut first)
        .map_err(|e| format!("{e:?}"))?;
    assert!(first.is_none());
    let second = owner
        .prepare_association(keys[0], 4)
        .map_err(|e| format!("{e:?}"))?
        .commit()
        .map_err(|e| format!("{e:?}"))?;
    assert!(matches!(
        owner.check_association(stale.as_ref().ok_or("lost stale handle")?),
        Err(AssociationError::Stale)
    ));
    assert!(matches!(
        owner.rollback_unpublished(&mut stale),
        Err(AssociationError::Stale)
    ));
    assert!(stale.is_some());
    owner
        .check_association(&second)
        .map_err(|e| format!("{e:?}"))?;
    assert_eq!(
        (owner.association_generation, owner.subscriber_generation),
        (2, 3)
    );
    owner.subscriber_generation = u64::MAX;
    let mut second = Some(second);
    assert!(matches!(
        owner.rollback_unpublished(&mut second),
        Err(AssociationError::GenerationExhausted)
    ));
    owner
        .check_association(second.as_ref().ok_or("lost second handle")?)
        .map_err(|e| format!("{e:?}"))?;
    owner.subscriber_generation = 3;
    owner
        .rollback_unpublished(&mut second)
        .map_err(|e| format!("{e:?}"))?;
    assert!(second.is_none());
    assert!(matches!(
        owner.rollback_unpublished(&mut second),
        Err(AssociationError::Stale)
    ));
    assert!(second.is_none());
    assert_eq!(owner.subscriber_generation, 4);
    owner.association_generation = u64::MAX;
    assert!(matches!(
        owner.prepare_association(keys[0], 3),
        Err(AssociationError::GenerationExhausted)
    ));
    owner.association_generation = 2;
    assert!(owner.is_unactivated());
    drop(owner);
    remove_fixture(&root)
}

#[test]
fn combined_loading_projection_checks_owner_and_one_coherent_revision() -> Result<(), String> {
    use ironleaf_java::gameplay::GameplayLimits;
    use ironleaf_java::gameplay_inventory::InventoryLimits;
    let root = temp_root()?;
    let other_root = temp_root()?;
    let (mut owner, mut issuer) = SharedAlphaOwner::resume_operational(checkpoint_fixture(&root)?)
        .map_err(|e| format!("{:?}", e.error))?;
    let (other, _) = SharedAlphaOwner::resume_operational(checkpoint_fixture(&other_root)?)
        .map_err(|e| format!("{:?}", e.error))?;
    let declaration = SharedResidentDeclaration::new(
        owner.players[1].identity,
        3,
        [201, 202, 203, 204, 205, 206, 207],
        InventoryLimits {
            maximum_payload_bytes: 512,
        },
        GameplayLimits {
            maximum_payload_bytes: 64,
        },
    );
    let mut permit = owner
        .reserve_resident(&mut issuer, declaration)
        .map_err(|e| format!("{e:?}"))?;
    assert!(matches!(
        other.loading_projection(&permit),
        Err(SharedOperationError::WrongOwner)
    ));
    let (world, motion) = owner
        .loading_projection(&permit)
        .map_err(|e| format!("{e:?}"))?;
    assert_eq!(
        world,
        owner.loading_world(&permit).map_err(|e| format!("{e:?}"))?
    );
    assert_eq!(
        motion,
        owner
            .loading_motion(&permit)
            .map_err(|e| format!("{e:?}"))?
    );
    assert!(motion.is_some());
    let original_revision = owner.players[1].motion.revision;
    owner.players[1].motion.revision = original_revision + 1;
    assert!(matches!(
        owner.loading_projection(&permit),
        Err(SharedOperationError::Snapshot(SharedCheckpointError::Shape))
    ));
    owner.players[1].motion.revision = original_revision;
    assert!(owner.loading_projection(&permit).is_ok());
    // Synthetic transfer exercises the persistent fence only, not host framing.
    let output = owner
        .prepare_output(&mut permit)
        .map_err(|e| format!("{e:?}"))?
        .ok_or("empty output")?;
    let receipt = output.commit();
    drop(receipt);
    assert!(owner.loading_projection(&permit).is_ok());
    assert!(matches!(
        owner.prepare_checkpoint(),
        Err(SharedCheckpointError::ActiveBinding)
    ));
    drop(permit);
    drop(owner);
    drop(other);
    remove_fixture(&root)?;
    remove_fixture(&other_root)
}

#[test]
fn loading_capture_revalidates_actual_initial_head_and_owner() -> Result<(), String> {
    use ironleaf_java::gameplay::GameplayLimits;
    use ironleaf_java::gameplay_inventory::InventoryLimits;
    let root = temp_root()?;
    let other_root = temp_root()?;
    let (mut owner, mut issuer) = SharedAlphaOwner::resume_operational(checkpoint_fixture(&root)?)
        .map_err(|e| format!("{:?}", e.error))?;
    let (mut other, _) = SharedAlphaOwner::resume_operational(checkpoint_fixture(&other_root)?)
        .map_err(|e| format!("{:?}", e.error))?;
    let declaration = SharedResidentDeclaration::new(
        owner.players[1].identity,
        3,
        [201, 202, 203, 204, 205, 206, 207],
        InventoryLimits {
            maximum_payload_bytes: 512,
        },
        GameplayLimits {
            maximum_payload_bytes: 64,
        },
    );
    let mut permit = owner
        .reserve_resident(&mut issuer, declaration)
        .map_err(|e| format!("{e:?}"))?;
    let capture = owner
        .capture_loading(&permit)
        .map_err(|e| format!("{e:?}"))?;
    assert_eq!(capture.entity_id(), 3);
    assert!(capture.motion().is_some());
    assert!(matches!(
        owner.capture_loading(&permit),
        Err(SharedOperationError::Busy)
    ));
    assert!(matches!(
        owner.prepare_output(&mut permit),
        Err(SharedOutputError::NativeCustodyOutstanding)
    ));
    let before_actor = owner
        .actors
        .view(owner.players[1].actor)
        .map_err(|e| format!("{e:?}"))?
        .revision;
    let before_inventory = owner
        .actors
        .view(owner.players[1].actor)
        .map_err(|e| format!("{e:?}"))?
        .inventory
        .clone();
    let before_cursor = owner.players[1].cursor.cursor();
    let before_menu = owner.players[1].cursor.revision();
    let request = ironleaf_java::play_inventory_request::InventoryRequest {
        state_id: 0,
        slot: 36,
        button: 0,
        mode: 0,
        changed_slots: 0,
        changed_mask: 0,
        predicted_slots: [None; 46],
        carried: None,
        opaque_components: false,
    };
    assert!(matches!(
        owner.apply_inventory(&mut permit, &request),
        Err(SharedOperationError::Busy)
    ));
    assert!(matches!(
        owner.close_inventory(&mut permit),
        Err(SharedOperationError::Busy)
    ));
    assert_eq!(
        owner
            .actors
            .view(owner.players[1].actor)
            .map_err(|e| format!("{e:?}"))?
            .revision,
        before_actor
    );
    assert_eq!(
        owner
            .actors
            .view(owner.players[1].actor)
            .map_err(|e| format!("{e:?}"))?
            .inventory,
        &before_inventory
    );
    assert_eq!(owner.players[1].cursor.cursor(), before_cursor);
    assert_eq!(owner.players[1].cursor.revision(), before_menu);
    assert!(matches!(
        other.validate_loading(&permit, &capture),
        Err(SharedOperationError::WrongOwner)
    ));
    owner
        .validate_loading(&permit, &capture)
        .map_err(|e| format!("{e:?}"))?;
    let saved_motion = owner.players[1].motion;
    owner.players[1].motion.flags ^= 1;
    assert!(matches!(
        owner.validate_loading(&permit, &capture),
        Err(SharedOperationError::Stale)
    ));
    owner.players[1].motion = saved_motion;
    let mut custody = Some(capture);
    assert!(matches!(
        other.rollback_loading(&permit, &mut custody),
        Err(SharedOperationError::WrongOwner)
    ));
    owner
        .validate_loading(&permit, custody.as_ref().ok_or("lost capture")?)
        .map_err(|e| format!("{e:?}"))?;
    let issuance = owner.players[1].loading_reservation;
    owner.players[1].loading_reservation = None;
    assert!(matches!(
        owner.validate_loading(&permit, custody.as_ref().ok_or("lost capture")?),
        Err(SharedOperationError::Stale)
    ));
    assert!(matches!(
        owner.rollback_loading(&permit, &mut custody),
        Err(SharedOperationError::Stale)
    ));
    assert!(custody.is_some());
    owner.players[1].loading_reservation = issuance;
    owner
        .rollback_loading(&permit, &mut custody)
        .map_err(|e| format!("{e:?}"))?;
    assert!(custody.is_none());
    let saved_epoch = owner.loading_epoch;
    owner.loading_epoch = u64::MAX;
    assert!(matches!(
        owner.capture_loading(&permit),
        Err(SharedOperationError::CounterOverflow)
    ));
    assert!(owner.players[1].loading_reservation.is_none());
    owner.loading_epoch = saved_epoch;
    let mut next = Some(
        owner
            .capture_loading(&permit)
            .map_err(|e| format!("{e:?}"))?,
    );
    owner
        .rollback_loading(&permit, &mut next)
        .map_err(|e| format!("{e:?}"))?;
    let abandoned = owner
        .capture_loading(&permit)
        .map_err(|e| format!("{e:?}"))?;
    drop(abandoned);
    assert!(matches!(
        owner.capture_loading(&permit),
        Err(SharedOperationError::Busy)
    ));
    assert!(matches!(
        owner.prepare_output(&mut permit),
        Err(SharedOutputError::NativeCustodyOutstanding)
    ));
    // Test-only reset: dropping the capture is intentionally not a rollback.
    owner.players[1].loading_reservation = None;
    let output = owner
        .prepare_output(&mut permit)
        .map_err(|e| format!("{e:?}"))?
        .ok_or("missing initial output")?;
    drop(output.commit());
    assert!(matches!(
        owner.capture_loading(&permit),
        Err(SharedOperationError::Busy) | Err(SharedOperationError::Stale)
    ));
    drop(permit);
    drop(owner);
    drop(other);
    remove_fixture(&root)?;
    remove_fixture(&other_root)
}

#[test]
fn retained_table_owner_loading_refuses_before_reservation() -> Result<(), String> {
    use ironleaf_java::gameplay::GameplayLimits;
    use ironleaf_java::gameplay_inventory::InventoryLimits;
    let root = temp_root()?;
    let (mut owner, mut issuer) = SharedAlphaOwner::resume_operational(checkpoint_fixture(&root)?)
        .map_err(|e| format!("{:?}", e.error))?;
    let declaration = SharedResidentDeclaration::new(
        owner.players[0].identity,
        3,
        [201, 202, 203, 204, 205, 206, 207],
        InventoryLimits {
            maximum_payload_bytes: 512,
        },
        GameplayLimits {
            maximum_payload_bytes: 64,
        },
    )
    .with_recovery_wire(
        crate::peer_publication::MenuWireDeclaration::new(0x7e, 0x7f, 0x13, 9)
            .map_err(|e| format!("{e:?}"))?,
    );
    let permit = owner
        .reserve_resident(&mut issuer, declaration)
        .map_err(|e| format!("{e:?}"))?;
    assert!(matches!(
        owner.capture_loading(&permit),
        Err(SharedOperationError::Mapping)
    ));
    assert!(owner.players[0].loading_reservation.is_none());
    assert!(
        owner.players[0]
            .peer
            .as_ref()
            .ok_or("missing peer")?
            .initial_loading_pending()
    );
    drop(permit);
    drop(owner);
    remove_fixture(&root)
}

#[test]
fn initial_loading_batch_drop_and_commit_preserve_one_fence() -> Result<(), String> {
    use ironleaf_java::gameplay::GameplayLimits;
    use ironleaf_java::gameplay_inventory::InventoryLimits;
    let root = temp_root()?;
    let (mut owner, mut issuer) = SharedAlphaOwner::resume_operational(checkpoint_fixture(&root)?)
        .map_err(|e| format!("{:?}", e.error))?;
    let declaration = SharedResidentDeclaration::new(
        owner.players[1].identity,
        3,
        [201, 202, 203, 204, 205, 206, 207],
        InventoryLimits {
            maximum_payload_bytes: 512,
        },
        GameplayLimits {
            maximum_payload_bytes: 64,
        },
    );
    let mut permit = owner
        .reserve_resident(&mut issuer, declaration)
        .map_err(|e| format!("{e:?}"))?;
    let mut capture = owner
        .capture_loading(&permit)
        .map_err(|e| format!("{e:?}"))?;
    let ids = owner.profile.items;
    let items = ironleaf_sim::crafting::SurvivalItems {
        log: ItemId(ids[0]),
        planks: ItemId(ids[1]),
        stick: ItemId(ids[2]),
        table: ItemId(ids[3]),
        cobblestone: ItemId(ids[4]),
        wooden_pickaxe: ItemId(ids[5]),
        stone_pickaxe: ItemId(ids[6]),
    };
    let rules =
        ironleaf_sim::crafting::RecipeRules::new(11, 19, 19).map_err(|e| format!("{e:?}"))?;
    let profile = crate::survival_resources::SurvivalResourceProfile::new(
        items,
        owner.profile.states,
        rules,
        owner.profile.stack_limit,
    )
    .map_err(|e| format!("{e:?}"))?;
    let states: Vec<_> = owner
        .profile
        .states
        .iter()
        .enumerate()
        .map(|(id, state)| crate::section_projection::StateMapping {
            state: *state,
            external_id: id as i32,
        })
        .collect();
    let valid = crate::survival_projection::FiniteSurvivalBindings::new(
        profile,
        [201, 202, 203, 204, 205, 206, 207],
        &states,
    )
    .map_err(|e| format!("{e:?}"))?;
    let wrong = crate::survival_projection::FiniteSurvivalBindings::new(
        profile,
        [301, 302, 303, 304, 305, 306, 307],
        &states,
    )
    .map_err(|e| format!("{e:?}"))?;
    owner
        .validate_loading_bindings(&permit, &capture, &valid)
        .map_err(|e| format!("{e:?}"))?;
    assert!(matches!(
        owner.validate_loading_bindings(&permit, &capture, &wrong),
        Err(SharedOperationError::Mapping)
    ));
    let initial = owner.players[1]
        .peer
        .as_ref()
        .ok_or("missing peer")?
        .initial_loading_packets()
        .ok_or("missing initial")?;
    {
        let guard = owner
            .prepare_initial_loading_batch(&permit, &mut capture)
            .map_err(|e| format!("{e:?}"))?;
        for (index, expected) in initial.as_slice().iter().enumerate() {
            let (id, bytes) = guard.packet(index).ok_or("missing reserved packet")?;
            assert_eq!(id, expected.id());
            assert_eq!(bytes, expected.bytes());
        }
        assert!(guard.packet(2).is_none());
    }
    owner
        .validate_loading(&permit, &capture)
        .map_err(|e| format!("{e:?}"))?;
    {
        let mut guard = owner
            .prepare_initial_loading_batch(&permit, &mut capture)
            .map_err(|e| format!("{e:?}"))?;
        let _frames = guard.prepare_frames().map_err(|e| format!("{e:?}"))?;
    }
    owner
        .validate_loading(&permit, &capture)
        .map_err(|e| format!("{e:?}"))?;
    assert!(owner.players[1].native_output.is_none());
    assert!(
        owner.players[1]
            .peer
            .as_ref()
            .ok_or("missing peer")?
            .initial_loading_pending()
    );
    let receipt = {
        let mut guard = owner
            .prepare_initial_loading_batch(&permit, &mut capture)
            .map_err(|e| format!("{e:?}"))?;
        guard
            .prepare_frames()
            .map_err(|e| format!("{e:?}"))?
            .commit()
    };
    assert!(matches!(
        owner.validate_loading(&permit, &capture),
        Err(SharedOperationError::Stale)
    ));
    assert_eq!(
        receipt.packet_lengths(),
        [
            initial.as_slice()[0].bytes().len(),
            initial.as_slice()[1].bytes().len(),
            0
        ]
    );
    for (index, expected) in initial.as_slice().iter().enumerate() {
        let frame = receipt.frame(index).ok_or("missing frame")?;
        let decoded = ironleaf_wire::frame::decode_uncompressed(
            frame,
            ironleaf_wire::frame::FrameLimits {
                maximum_body_bytes: 517,
                maximum_length_prefix_bytes: 5,
            },
        )
        .map_err(|e| format!("{e:?}"))?
        .ok_or("incomplete frame")?;
        assert_eq!(decoded.id, expected.id());
        assert_eq!(decoded.payload, expected.bytes());
        assert_eq!(decoded.consumed, frame.len());
    }
    assert!(receipt.frame(2).is_none());
    assert!(owner.players[1].loading_reservation.is_none());
    assert!(owner.players[1].native_output.is_some());
    assert!(
        owner.players[1]
            .peer
            .as_ref()
            .ok_or("missing peer")?
            .output_head()
            .is_none()
    );
    drop(receipt);
    assert!(matches!(
        owner.prepare_output(&mut permit),
        Err(SharedOutputError::NativeCustodyOutstanding)
    ));
    assert!(matches!(
        owner.prepare_checkpoint(),
        Err(SharedCheckpointError::ActiveBinding)
    ));
    drop(permit);
    drop(owner);
    remove_fixture(&root)
}

#[test]
fn shared_output_head_positions_advance_within_one_queued_publication() -> Result<(), String> {
    use ironleaf_java::gameplay::GameplayLimits;
    use ironleaf_java::gameplay_inventory::InventoryLimits;
    let root = temp_root()?;
    let owner = SharedAlphaOwner::resume(checkpoint_fixture(&root)?)
        .map_err(|e| format!("{:?}", e.error))?;
    let profile = SharedPeerProfile::new(&owner.profile, [201, 202, 203, 204, 205, 206, 207])
        .map_err(|e| format!("{e:?}"))?;
    let actor = owner
        .actors
        .view(owner.players[0].actor)
        .map_err(|e| format!("{e:?}"))?;
    let mut peer = SharedPeerProtocol::new(
        profile,
        1,
        actor.inventory,
        owner.players[0].cursor.cursor(),
        InventoryLimits {
            maximum_payload_bytes: 512,
        },
        GameplayLimits {
            maximum_payload_bytes: 64,
        },
    )
    .map_err(|e| format!("{e:?}"))?;
    assert!(peer.output_head().is_some());
    assert_eq!(peer.output_position(), Some((1, 0)));
    // Exercise the private queue primitive only; this is not native settlement.
    peer.transfer_head(1);
    assert!(peer.output_head().is_some());
    assert_eq!(peer.output_position(), Some((1, 1)));
    peer.transfer_head(1);
    assert!(peer.output_head().is_none());
    drop(peer);
    drop(owner);
    remove_fixture(&root)
}

#[test]
fn shared_output_reservation_retains_head_and_fences_native_custody() -> Result<(), String> {
    use ironleaf_java::gameplay::GameplayLimits;
    use ironleaf_java::gameplay_inventory::InventoryLimits;
    let root = temp_root()?;
    let other_root = temp_root()?;
    let (mut owner, mut issuer) = SharedAlphaOwner::resume_operational(checkpoint_fixture(&root)?)
        .map_err(|e| format!("{:?}", e.error))?;
    let (mut other, _) = SharedAlphaOwner::resume_operational(checkpoint_fixture(&other_root)?)
        .map_err(|e| format!("{:?}", e.error))?;
    let player = owner.players[1].identity;
    let declaration = SharedResidentDeclaration::new(
        player,
        3,
        [201, 202, 203, 204, 205, 206, 207],
        InventoryLimits {
            maximum_payload_bytes: 512,
        },
        GameplayLimits {
            maximum_payload_bytes: 64,
        },
    );
    let mut permit = owner
        .reserve_resident(&mut issuer, declaration)
        .map_err(|e| format!("{e:?}"))?;
    assert!(matches!(
        other.prepare_output(&mut permit),
        Err(shared_model_api::SharedOutputError::Association(
            SharedOperationError::WrongOwner
        ))
    ));
    let generation = owner.players[1].peer.as_ref().ok_or("peer")?.generation();
    owner.players[1]
        .peer
        .as_mut()
        .ok_or("peer")?
        .test_set_generation(generation + 1);
    assert!(matches!(
        owner.prepare_output(&mut permit),
        Err(shared_model_api::SharedOutputError::Association(
            SharedOperationError::Stale
        ))
    ));
    owner.players[1]
        .peer
        .as_mut()
        .ok_or("peer")?
        .test_set_generation(generation);
    owner.players[1]
        .peer
        .as_mut()
        .ok_or("peer")?
        .test_set_output_publication(u64::MAX);
    assert!(matches!(
        owner.prepare_output(&mut permit),
        Err(shared_model_api::SharedOutputError::CounterOverflow)
    ));
    assert!(
        owner.players[1]
            .peer
            .as_ref()
            .ok_or("peer")?
            .output_head()
            .is_some()
    );
    owner.players[1]
        .peer
        .as_mut()
        .ok_or("peer")?
        .test_set_output_publication(0);
    let before = owner.players[1]
        .peer
        .as_ref()
        .ok_or("peer")?
        .output_head()
        .ok_or("head")?;
    let expected = (before.id(), before.bytes().to_vec());
    let reservation = owner
        .prepare_output(&mut permit)
        .map_err(|e| format!("{e:?}"))?
        .ok_or("empty")?;
    assert_eq!(
        (reservation.packet_id(), reservation.payload()),
        (expected.0, expected.1.as_slice())
    );
    let source = reservation.source();
    drop(reservation);
    let reservation = owner
        .prepare_output(&mut permit)
        .map_err(|e| format!("{e:?}"))?
        .ok_or("empty")?;
    assert_eq!(reservation.source(), source);
    assert_eq!(
        (reservation.packet_id(), reservation.payload()),
        (expected.0, expected.1.as_slice())
    );
    let receipt = reservation.commit();
    assert_eq!(receipt.source(), source);
    drop(receipt);
    assert!(matches!(
        owner.prepare_output(&mut permit),
        Err(shared_model_api::SharedOutputError::NativeCustodyOutstanding)
    ));
    assert!(owner.players[1].native_output.is_some());
    assert!(!owner.is_unactivated());
    assert!(matches!(
        owner.prepare_checkpoint(),
        Err(SharedCheckpointError::ActiveBinding)
    ));
    // Isolate the fence from the other active-peer checks: this synthetic
    // assignment does not constitute a real cross-owner receipt or release.
    other.players[1].native_output = Some(source);
    assert!(matches!(
        other.prepare_checkpoint(),
        Err(SharedCheckpointError::ActivePeer)
    ));
    let other_player = other.players[1].identity;
    assert!(matches!(
        other.prepare_inventory_click(other_player, 7, 0, 0, ClickButton::Left),
        Err(SharedInventoryError::ActiveBinding)
    ));
    assert!(!other.is_unactivated());
    drop(permit);
    drop(owner);
    drop(other);
    remove_fixture(&root)?;
    remove_fixture(&other_root)
}

#[test]
fn paired_model_permit_checks_owner_and_loading_but_refuses_missing_policy() -> Result<(), String> {
    use ironleaf_java::gameplay::GameplayLimits;
    use ironleaf_java::gameplay_inventory::InventoryLimits;
    let root = temp_root()?;
    let (mut owner, mut issuer) = SharedAlphaOwner::resume_operational(checkpoint_fixture(&root)?)
        .map_err(|e| format!("{:?}", e.error))?;
    let other_root = temp_root()?;
    let (other, mut other_issuer) =
        SharedAlphaOwner::resume_operational(checkpoint_fixture(&other_root)?)
            .map_err(|e| format!("{:?}", e.error))?;
    let player = owner.players[1].identity;
    let declaration = || {
        SharedResidentDeclaration::new(
            player,
            3,
            [201, 202, 203, 204, 205, 206, 207],
            InventoryLimits {
                maximum_payload_bytes: 512,
            },
            GameplayLimits {
                maximum_payload_bytes: 64,
            },
        )
    };
    assert!(matches!(
        owner.reserve_resident(&mut other_issuer, declaration()),
        Err(SharedOperationError::WrongOwner)
    ));
    let mut permit = owner
        .reserve_resident(&mut issuer, declaration())
        .map_err(|e| format!("{e:?}"))?;
    assert!(matches!(
        other.loading_world(&permit),
        Err(SharedOperationError::WrongOwner)
    ));
    assert!(owner.loading_world(&permit).is_ok());
    assert!(
        owner
            .loading_motion(&permit)
            .map_err(|e| format!("{e:?}"))?
            .is_some()
    );
    while owner
        .pop_output(&mut permit)
        .map_err(|e| format!("{e:?}"))?
        .is_some()
    {}
    let request = peer_test_decode_click(0, 37, 0, 0, &[(37, Some((203, 2)))], None)?;
    let before = peer_test_state(&owner)?;
    assert!(matches!(
        owner.apply_inventory(&mut permit, &request),
        Err(SharedOperationError::TrackingUnavailable)
    ));
    assert!(matches!(
        owner.close_inventory(&mut permit),
        Err(SharedOperationError::TrackingUnavailable)
    ));
    assert_eq!(peer_test_state(&owner)?, before);
    owner.players[1].tracking = Some(crate::action_tracking::ActionTracking::Legacy(
        crate::action_sequence::ActionSequence::new(),
    ));
    assert!(matches!(
        owner.apply_inventory(&mut permit, &request),
        Err(SharedOperationError::TrackingUnavailable)
    ));
    assert_eq!(peer_test_state(&owner)?, before);
    drop(permit);
    assert!(matches!(
        owner.prepare_checkpoint(),
        Err(SharedCheckpointError::ActiveBinding)
    ));
    drop(owner);
    drop(other);
    remove_fixture(&root)?;
    remove_fixture(&other_root)
}

#[test]
fn declared_controlled_tracker_is_profile_bound_and_reservation_is_atomic() -> Result<(), String> {
    use crate::fractional_survival::{
        ControlledBreakability, ControlledMiningCell, ControlledMiningPolicy,
    };
    use crate::survival_resources::SurvivalResourceProfile;
    use ironleaf_java::gameplay::GameplayLimits;
    use ironleaf_java::gameplay_inventory::InventoryLimits;
    use ironleaf_java::play_inventory_request::{InventoryRequest, PredictedStack, damage_hash};
    use ironleaf_sim::crafting::{RecipeRules, SurvivalItems};
    let root = temp_root()?;
    let (mut owner, mut issuer) = SharedAlphaOwner::resume_operational(checkpoint_fixture(&root)?)
        .map_err(|e| format!("{:?}", e.error))?;
    let stored = &owner.profile;
    let ids = stored.items;
    let states = stored.states;
    let items = SurvivalItems {
        log: ItemId(ids[0]),
        planks: ItemId(ids[1]),
        stick: ItemId(ids[2]),
        table: ItemId(ids[3]),
        cobblestone: ItemId(ids[4]),
        wooden_pickaxe: ItemId(ids[5]),
        stone_pickaxe: ItemId(ids[6]),
    };
    let rules = RecipeRules::new(11, 19, 19).map_err(|e| format!("{e:?}"))?;
    let make_policy = |stack_limit| -> Result<ControlledMiningPolicy, String> {
        let profile = SurvivalResourceProfile::new(items, states, rules, stack_limit)
            .map_err(|e| format!("{e:?}"))?;
        let cell = ControlledMiningCell::new(ControlledBreakability::Break, true, 2, 3, 0)
            .map_err(|e| format!("{e:?}"))?;
        ControlledMiningPolicy::new(profile, [[cell; 4]; 5], 10, 40).map_err(|e| format!("{e:?}"))
    };
    let matched = make_policy(64)?;
    let mismatched = make_policy(32)?;
    let player = owner.players[1].identity;
    let declare = |policy, bytes| {
        SharedResidentDeclaration::new(
            player,
            3,
            [201, 202, 203, 204, 205, 206, 207],
            InventoryLimits {
                maximum_payload_bytes: bytes,
            },
            GameplayLimits {
                maximum_payload_bytes: 64,
            },
        )
        .with_mining_policy(policy)
    };
    let before = peer_test_state(&owner)?;
    assert!(matches!(
        owner.reserve_resident(&mut issuer, declare(mismatched, 512)),
        Err(SharedOperationError::MiningPolicyMismatch)
    ));
    assert_eq!(peer_test_state(&owner)?, before);
    assert_eq!(
        (owner.association_generation, owner.subscriber_generation),
        (0, 0)
    );
    let cell = ControlledMiningCell::new(ControlledBreakability::Break, true, 2, 3, 0)
        .map_err(|e| format!("{e:?}"))?;
    let wrap = |profile| {
        ControlledMiningPolicy::new(profile, [[cell; 4]; 5], 10, 40).map_err(|e| format!("{e:?}"))
    };
    let mut other_items = items;
    other_items.log = ItemId(999);
    let mut other_states = states;
    other_states[1] = BlockState(999);
    let other_rules = RecipeRules::new(12, 19, 19).map_err(|e| format!("{e:?}"))?;
    let extra_protected = SurvivalResourceProfile::new(items, states, rules, 64)
        .map_err(|e| format!("{e:?}"))?
        .with_protected_solid(BlockState(999))
        .map_err(|e| format!("{e:?}"))?;
    for mismatch in [
        wrap(
            SurvivalResourceProfile::new(other_items, states, rules, 64)
                .map_err(|e| format!("{e:?}"))?,
        )?,
        wrap(
            SurvivalResourceProfile::new(items, other_states, rules, 64)
                .map_err(|e| format!("{e:?}"))?,
        )?,
        wrap(
            SurvivalResourceProfile::new(items, states, other_rules, 64)
                .map_err(|e| format!("{e:?}"))?,
        )?,
        wrap(extra_protected)?,
    ] {
        assert!(matches!(
            owner.reserve_resident(&mut issuer, declare(mismatch, 512)),
            Err(SharedOperationError::MiningPolicyMismatch)
        ));
        assert_eq!(peer_test_state(&owner)?, before);
        assert_eq!(
            (owner.association_generation, owner.subscriber_generation),
            (0, 0)
        );
    }
    assert!(matches!(
        owner.reserve_resident(&mut issuer, declare(matched, 1)),
        Err(SharedOperationError::Publication(_))
    ));
    assert_eq!(peer_test_state(&owner)?, before);
    assert_eq!(
        (owner.association_generation, owner.subscriber_generation),
        (0, 0)
    );
    let mut permit = owner
        .reserve_resident(&mut issuer, declare(matched, 512))
        .map_err(|e| format!("{e:?}"))?;
    assert_eq!(owner.ground.tick(), 9);
    match owner.players[1].tracking.as_ref() {
        Some(crate::action_tracking::ActionTracking::Resource(progress)) => {
            assert_eq!(progress.profile().material(), states[2]);
            assert_eq!(progress.profile().resource(), ItemId(ids[4]));
            assert_eq!(progress.profile().tool(), ItemId(ids[6]));
            assert_eq!(progress.profile().tool_durability(), 19);
            assert_eq!(progress.timing().hand_ticks(), 2);
            assert_eq!(progress.timing().tool_ticks(), 2);
            assert_eq!(progress.pending_ack(), None);
            assert_eq!(progress.attempt(), None);
        }
        _ => return Err("missing controlled tracker".into()),
    }
    assert_eq!(owner.players[1].mining_policy, Some(matched));
    while owner
        .pop_output(&mut permit)
        .map_err(|e| format!("{e:?}"))?
        .is_some()
    {}
    let request = InventoryRequest {
        state_id: 0,
        slot: 36,
        button: 0,
        mode: 0,
        changed_slots: 1,
        changed_mask: 1u64 << 36,
        predicted_slots: [None; 46],
        carried: Some(PredictedStack {
            item_id: 207,
            count: 1,
            damage_hash: Some(damage_hash(2)),
        }),
        opaque_components: false,
    };
    let tracker = owner.players[1].tracking.take().ok_or("missing tracker")?;
    owner.players[1].tracking = Some(crate::action_tracking::ActionTracking::Legacy(
        crate::action_sequence::ActionSequence::new(),
    ));
    assert!(matches!(
        owner.apply_inventory(&mut permit, &request),
        Err(SharedOperationError::TrackerMismatch)
    ));
    owner.players[1].tracking = Some(tracker);
    let applied = owner
        .apply_inventory(&mut permit, &request)
        .map_err(|e| format!("{e:?}"))?;
    assert_eq!(applied.outcome(), SharedOperationOutcome::Applied);
    let inventory = applied.inventory().ok_or("missing inventory")?;
    assert!(inventory.slots[0].is_none());
    let carried = inventory.cursor.ok_or("missing stone pickaxe")?;
    assert_eq!(carried.item(), ItemId(ids[6]));
    assert_eq!(carried.count(), 1);
    assert_eq!(carried.wear().map(|wear| wear.damage()), Some(2));
    assert!(applied.into_inventory().is_some());
    assert_eq!(owner.players[1].motion.revision, 8);
    assert_eq!(owner.ground.tick(), 9);
    assert!(
        owner
            .pop_output(&mut permit)
            .map_err(|e| format!("{e:?}"))?
            .is_some()
    );
    let mut rejected = request;
    rejected.state_id = 1;
    rejected.opaque_components = true;
    let refused = owner
        .apply_inventory(&mut permit, &rejected)
        .map_err(|e| format!("{e:?}"))?;
    assert_eq!(
        refused.outcome(),
        SharedOperationOutcome::Refused(SharedPeerRefusal::Components)
    );
    assert!(refused.inventory().is_none());
    assert!(refused.into_inventory().is_none());
    assert_eq!(owner.players[1].motion.revision, 8);
    drop(permit);
    assert!(matches!(
        owner.prepare_checkpoint(),
        Err(SharedCheckpointError::ActiveBinding)
    ));
    drop(owner);
    remove_fixture(&root)
}

#[test]
fn retained_table_initialization_keeps_real_binding_and_holds_unfinished_routes()
-> Result<(), String> {
    use ironleaf_java::gameplay::GameplayLimits;
    use ironleaf_java::gameplay_inventory::InventoryLimits;
    let root = temp_root()?;
    let (mut owner, mut issuer) = SharedAlphaOwner::resume_operational(checkpoint_fixture(&root)?)
        .map_err(|e| format!("{:?}", e.error))?;
    let player = owner.players[0].identity;
    let table_before = owner.table;
    let make_declaration = || {
        SharedResidentDeclaration::new(
            player,
            3,
            [201, 202, 203, 204, 205, 206, 207],
            InventoryLimits {
                maximum_payload_bytes: 512,
            },
            GameplayLimits {
                maximum_payload_bytes: 64,
            },
        )
    };
    assert!(matches!(
        owner.reserve_resident(&mut issuer, make_declaration()),
        Err(SharedOperationError::Mapping)
    ));
    assert_eq!(owner.table, table_before);
    let wire = crate::peer_publication::MenuWireDeclaration::new(0x7e, 0x7f, 0x13, 9)
        .map_err(|e| format!("{e:?}"))?;
    let mut permit = owner
        .reserve_resident(&mut issuer, make_declaration().with_recovery_wire(wire))
        .map_err(|e| format!("{e:?}"))?;
    let peer = owner.players[0]
        .peer
        .as_ref()
        .ok_or("missing recovery peer")?;
    assert!(peer.recovery_blocked().map_err(|e| format!("{e:?}"))?);
    let packets = peer
        .initial_loading_packets()
        .ok_or("missing initial publication")?;
    assert_eq!(packets.len(), 3);
    assert_eq!(packets.as_slice()[0].id(), 0x7e);
    assert_eq!(packets.as_slice()[1].id(), 0x12);
    assert_eq!(packets.as_slice()[2].id(), 0x6b);
    let limits = ironleaf_java::menu_lifecycle::MenuLifecycleLimits {
        maximum_payload_bytes: 512,
    };
    let screen =
        ironleaf_java::menu_lifecycle::decode_open_screen(packets.as_slice()[0].bytes(), limits)
            .map_err(|e| format!("{e:?}"))?;
    let close = ironleaf_java::menu_lifecycle::encode_close_container(
        ironleaf_java::menu_lifecycle::CloseContainer {
            container_id: screen.container_id,
        },
        limits,
    )
    .map_err(|e| format!("{e:?}"))?;
    let wrong_close = ironleaf_java::menu_lifecycle::encode_close_container(
        ironleaf_java::menu_lifecycle::CloseContainer { container_id: 0 },
        limits,
    )
    .map_err(|e| format!("{e:?}"))?;
    let (encoded_id, id_len) = ironleaf_wire::primitive::encode_varint(screen.container_id);
    let mut click = encoded_id[..id_len].to_vec();
    click.extend_from_slice(&[0, 0, 1, 0, 0, 0, 0]);
    let wrong_click = [0, 0, 0, 1, 0, 0, 0, 0];
    assert!(matches!(
        owner.apply_recovery_payload(&mut permit, &click),
        Err(SharedOperationError::TrackingUnavailable)
    ));
    assert!(matches!(
        owner.apply_recovery_payload(&mut permit, &wrong_click),
        Err(SharedOperationError::Mapping)
    ));
    assert!(matches!(
        owner.close_recovery_payload(&mut permit, &close),
        Err(SharedOperationError::TrackingUnavailable)
    ));
    assert!(matches!(
        owner.close_recovery_payload(&mut permit, &wrong_close),
        Err(SharedOperationError::Mapping)
    ));
    assert!(matches!(
        owner.capture_loading(&permit),
        Err(SharedOperationError::Mapping)
    ));
    assert!(matches!(
        owner.prepare_output(&mut permit),
        Err(SharedOutputError::Association(SharedOperationError::Busy))
    ));
    let request = ironleaf_java::play_inventory_request::InventoryRequest {
        state_id: 0,
        slot: 1,
        button: 0,
        mode: 0,
        changed_slots: 0,
        changed_mask: 0,
        predicted_slots: [None; 46],
        carried: None,
        opaque_components: false,
    };
    assert!(matches!(
        owner.apply_inventory(&mut permit, &request),
        Err(SharedOperationError::Busy)
    ));
    assert!(matches!(
        owner.close_inventory(&mut permit),
        Err(SharedOperationError::Busy)
    ));
    assert_eq!(owner.table, table_before);
    drop(owner);
    remove_fixture(&root)
}

#[test]
fn synthetic_recovery_withdrawal_and_close_keep_peer_custody() -> Result<(), String> {
    use crate::fractional_survival::{
        ControlledBreakability, ControlledMiningCell, ControlledMiningPolicy,
    };
    use crate::survival_resources::SurvivalResourceProfile;
    use ironleaf_java::gameplay::GameplayLimits;
    use ironleaf_java::gameplay_inventory::InventoryLimits;
    use ironleaf_sim::crafting::{RecipeRules, SurvivalItems};
    let root = temp_root()?;
    let (mut owner, mut issuer) = SharedAlphaOwner::resume_operational(checkpoint_fixture(&root)?)
        .map_err(|e| format!("{:?}", e.error))?;
    let ids = owner.profile.items;
    let items = SurvivalItems {
        log: ItemId(ids[0]),
        planks: ItemId(ids[1]),
        stick: ItemId(ids[2]),
        table: ItemId(ids[3]),
        cobblestone: ItemId(ids[4]),
        wooden_pickaxe: ItemId(ids[5]),
        stone_pickaxe: ItemId(ids[6]),
    };
    let rules = RecipeRules::new(11, 19, 19).map_err(|e| format!("{e:?}"))?;
    let profile = SurvivalResourceProfile::new(items, owner.profile.states, rules, 64)
        .map_err(|e| format!("{e:?}"))?;
    let cell = ControlledMiningCell::new(ControlledBreakability::Break, true, 2, 3, 0)
        .map_err(|e| format!("{e:?}"))?;
    let policy = ControlledMiningPolicy::new(profile, [[cell; 4]; 5], 10, 40)
        .map_err(|e| format!("{e:?}"))?;
    let wire = crate::peer_publication::MenuWireDeclaration::new(0x7e, 0x7f, 0x13, 9)
        .map_err(|e| format!("{e:?}"))?;
    let player = owner.players[0].identity;
    let declaration = SharedResidentDeclaration::new(
        player,
        3,
        [201, 202, 203, 204, 205, 206, 207],
        InventoryLimits {
            maximum_payload_bytes: 512,
        },
        GameplayLimits {
            maximum_payload_bytes: 64,
        },
    )
    .with_recovery_wire(wire)
    .with_mining_policy(policy);
    let mut permit = owner
        .reserve_resident(&mut issuer, declaration)
        .map_err(|e| format!("{e:?}"))?;
    let packets = owner.players[0]
        .peer
        .as_ref()
        .ok_or("missing peer")?
        .initial_loading_packets()
        .ok_or("missing initial")?;
    let limits = ironleaf_java::menu_lifecycle::MenuLifecycleLimits {
        maximum_payload_bytes: 512,
    };
    let screen =
        ironleaf_java::menu_lifecycle::decode_open_screen(packets.as_slice()[0].bytes(), limits)
            .map_err(|e| format!("{e:?}"))?;
    let content = ironleaf_java::gameplay_inventory::decode_container_content(
        packets.as_slice()[1].bytes(),
        InventoryLimits {
            maximum_payload_bytes: 512,
        },
    )
    .map_err(|e| format!("{e:?}"))?;
    let other_before = owner
        .actors
        .view(owner.players[1].actor)
        .map_err(|e| format!("{e:?}"))?
        .inventory
        .clone();
    let original_tool = owner
        .actors
        .view(owner.players[0].actor)
        .map_err(|e| format!("{e:?}"))?
        .inventory
        .slots()[0];
    // Test-only draining simulates an empty queue; it proves no native delivery.
    while owner
        .pop_output(&mut permit)
        .map_err(|e| format!("{e:?}"))?
        .is_some()
    {}
    let state = content.content.state_id;
    let close = ironleaf_java::menu_lifecycle::encode_close_container(
        ironleaf_java::menu_lifecycle::CloseContainer {
            container_id: screen.container_id,
        },
        limits,
    )
    .map_err(|e| format!("{e:?}"))?;
    let before = peer_test_state(&owner)?;
    owner.players[0]
        .peer
        .as_mut()
        .ok_or("missing peer")?
        .test_set_inventory_payload_limit(1);
    let valid_but_unencodable = recovery_click_bytes(
        screen.container_id,
        state,
        38,
        &[(38, Some((203, 2)))],
        None,
    );
    assert!(matches!(
        owner.apply_recovery_payload(&mut permit, &valid_but_unencodable),
        Err(SharedOperationError::Publication(_))
    ));
    assert_eq!(peer_test_state(&owner)?, before);
    owner.players[0]
        .peer
        .as_mut()
        .ok_or("missing peer")?
        .test_set_inventory_payload_limit(512);
    let deferred = owner
        .close_recovery_payload(&mut permit, &close)
        .map_err(|e| format!("{e:?}"))?;
    assert_eq!(
        deferred.outcome(),
        SharedOperationOutcome::Refused(SharedPeerRefusal::DeferredClose)
    );
    while owner
        .pop_output(&mut permit)
        .map_err(|e| format!("{e:?}"))?
        .is_some()
    {}
    let insert = recovery_click_bytes(screen.container_id, state + 1, 1, &[], None);
    let forbidden = owner
        .apply_recovery_payload(&mut permit, &insert)
        .map_err(|e| format!("{e:?}"))?;
    assert_eq!(
        forbidden.outcome(),
        SharedOperationOutcome::Refused(SharedPeerRefusal::RecoveryPolicy)
    );
    while owner
        .pop_output(&mut permit)
        .map_err(|e| format!("{e:?}"))?
        .is_some()
    {}
    let incorrect = recovery_click_bytes(screen.container_id, state + 2, 38, &[], None);
    let refusal = owner
        .apply_recovery_payload(&mut permit, &incorrect)
        .map_err(|e| format!("{e:?}"))?;
    assert_eq!(
        refusal.outcome(),
        SharedOperationOutcome::Refused(SharedPeerRefusal::Prediction)
    );
    while owner
        .pop_output(&mut permit)
        .map_err(|e| format!("{e:?}"))?
        .is_some()
    {}
    assert_eq!(peer_test_state(&owner)?, before);
    let begin = recovery_mode_bytes(
        screen.container_id,
        state + 3,
        -999,
        0,
        5,
        &[],
        Some((203, 2)),
    );
    assert_eq!(
        owner
            .apply_recovery_payload(&mut permit, &begin)
            .map_err(|e| format!("{e:?}"))?
            .outcome(),
        SharedOperationOutcome::DragCollected(0)
    );
    let table_target =
        recovery_mode_bytes(screen.container_id, state + 3, 1, 1, 5, &[], Some((203, 2)));
    assert_eq!(
        owner
            .apply_recovery_payload(&mut permit, &table_target)
            .map_err(|e| format!("{e:?}"))?
            .outcome(),
        SharedOperationOutcome::Refused(SharedPeerRefusal::Drag)
    );
    while owner
        .pop_output(&mut permit)
        .map_err(|e| format!("{e:?}"))?
        .is_some()
    {}
    let restart = recovery_mode_bytes(
        screen.container_id,
        state + 4,
        -999,
        0,
        5,
        &[],
        Some((203, 2)),
    );
    assert_eq!(
        owner
            .apply_recovery_payload(&mut permit, &restart)
            .map_err(|e| format!("{e:?}"))?
            .outcome(),
        SharedOperationOutcome::DragCollected(0)
    );
    let target = recovery_mode_bytes(
        screen.container_id,
        state + 4,
        38,
        1,
        5,
        &[],
        Some((203, 2)),
    );
    assert_eq!(
        owner
            .apply_recovery_payload(&mut permit, &target)
            .map_err(|e| format!("{e:?}"))?
            .outcome(),
        SharedOperationOutcome::DragCollected(1)
    );
    let put_cursor = recovery_mode_bytes(
        screen.container_id,
        state + 4,
        -999,
        2,
        5,
        &[(38, Some((203, 2)))],
        None,
    );
    owner
        .apply_recovery_payload(&mut permit, &put_cursor)
        .map_err(|e| format!("{e:?}"))?;
    while owner
        .pop_output(&mut permit)
        .map_err(|e| format!("{e:?}"))?
        .is_some()
    {}
    let withdraw = recovery_click_bytes(
        screen.container_id,
        state + 5,
        1,
        &[(1, None)],
        Some((202, 2)),
    );
    owner
        .apply_recovery_payload(&mut permit, &withdraw)
        .map_err(|e| format!("{e:?}"))?;
    assert!(owner.table.iter().all(Option::is_none));
    while owner
        .pop_output(&mut permit)
        .map_err(|e| format!("{e:?}"))?
        .is_some()
    {}
    let put_withdrawal = recovery_click_bytes(
        screen.container_id,
        state + 6,
        39,
        &[(39, Some((202, 2)))],
        None,
    );
    owner
        .apply_recovery_payload(&mut permit, &put_withdrawal)
        .map_err(|e| format!("{e:?}"))?;
    while owner
        .pop_output(&mut permit)
        .map_err(|e| format!("{e:?}"))?
        .is_some()
    {}
    let no_op = recovery_click_bytes(screen.container_id, state + 7, 40, &[], None);
    owner
        .apply_recovery_payload(&mut permit, &no_op)
        .map_err(|e| format!("{e:?}"))?;
    while owner
        .pop_output(&mut permit)
        .map_err(|e| format!("{e:?}"))?
        .is_some()
    {}
    let before_replay = peer_test_state(&owner)?;
    let replay = owner
        .apply_recovery_payload(&mut permit, &no_op)
        .map_err(|e| format!("{e:?}"))?;
    assert_eq!(
        replay.outcome(),
        SharedOperationOutcome::Refused(SharedPeerRefusal::Replay)
    );
    while owner
        .pop_output(&mut permit)
        .map_err(|e| format!("{e:?}"))?
        .is_some()
    {}
    assert_eq!(peer_test_state(&owner)?, before_replay);
    owner
        .close_recovery_payload(&mut permit, &close)
        .map_err(|e| format!("{e:?}"))?;
    assert_eq!(owner.table_owner, None);
    assert_eq!(
        owner
            .actors
            .view(owner.players[1].actor)
            .map_err(|e| format!("{e:?}"))?
            .inventory,
        &other_before
    );
    assert_eq!(
        owner
            .actors
            .view(owner.players[0].actor)
            .map_err(|e| format!("{e:?}"))?
            .inventory
            .slots()[0],
        original_tool
    );
    assert_eq!(owner.players[0].cursor.cursor(), None);
    drop(permit);
    drop(owner);
    remove_fixture(&root)
}
