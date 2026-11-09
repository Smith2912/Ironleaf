//! Synthetic peer publication checks composed with original ground/pickup guards.
//! No Ready, earned credit, native authentication or physical output is invented.
//! Actual V2 preview consumption is covered by the shared item model tests.
use super::*;
use crate::{
    actors::{ActorLimits, ActorState, Actors},
    ground_pickup::{PickupIntent, PickupPolicy, prepare_ground_pickup},
};
use ironleaf_model::{BlockPos, BlockState, ChunkPos};
use ironleaf_sim::{
    ground_items::{GroundChange, GroundItem, GroundItems},
    inventory::{InventorySession, ToolWear},
};
use ironleaf_storage::shared_alpha_record::SurvivalProfile;

const GENERATION: u64 = 7;
const ENTITIES: [i32; 2] = [3, 4];
fn show(error: impl core::fmt::Debug) -> String {
    format!("{error:?}")
}
fn profile() -> Result<SharedPeerProfile, String> {
    SharedPeerProfile::new(
        &SurvivalProfile {
            binding: [1; 16],
            items: [101, 102, 103, 104, 105, 106, 107],
            states: [0, 11, 12, 13, 14, 15].map(BlockState),
            tool_durability: [11, 19],
            stack_limit: 64,
            protected: vec![],
        },
        [201, 202, 203, 204, 205, 206, 207],
    )
    .map_err(show)
}
fn inventory() -> Result<Inventory, String> {
    Inventory::new(
        MAXIMUM_OWNED_INVENTORY_SLOTS,
        MAXIMUM_OWNED_INVENTORY_SLOTS,
        64,
    )
    .map_err(show)
}
fn peer(
    entity: i32,
    inventory: &Inventory,
    cursor: Option<Stack>,
) -> Result<SharedPeerProtocol, String> {
    let mut peer = SharedPeerProtocol::new_declared(
        profile()?,
        GENERATION,
        entity,
        inventory,
        cursor,
        InventoryLimits {
            maximum_payload_bytes: 512,
        },
        ironleaf_java::gameplay::GameplayLimits {
            maximum_payload_bytes: 64,
        },
    )
    .map_err(show)?;
    drain(&mut peer)?;
    Ok(peer)
}
fn drain(peer: &mut SharedPeerProtocol) -> Result<Vec<EncodedPacket>, String> {
    let mut packets = Vec::new();
    while let Some(packet) = peer.output_head().copied() {
        let (publication, _) = peer.output_position().ok_or("output position overflow")?;
        packets.push(packet);
        // Scripted transfer of an actual queued head; no physical write claimed.
        peer.transfer_head(publication);
    }
    Ok(packets)
}
fn state(peer: &SharedPeerProtocol) -> String {
    let packets: Vec<_> = peer
        .state
        .outbox
        .iter()
        .map(|p| (p.id(), p.bytes().to_vec()))
        .collect();
    format!(
        "{} {:?} {:?} {:?} {} {} {} {:?} {:?} {} {:?}",
        peer.state.inventory_state,
        *peer.state.inventory_clicks,
        peer.state.inventory_drag,
        peer.visible,
        peer.state.queued,
        peer.output_publication,
        peer.output_head,
        peer.state.last_refusal,
        peer.state.last_refusal_request,
        peer.state.refusals,
        packets
    )
}
fn ids(packets: &[EncodedPacket]) -> Vec<i32> {
    packets.iter().map(EncodedPacket::id).collect()
}
fn seed_history_and_drag(peer: &mut SharedPeerProtocol, cursor: Stack) {
    let mut history = InventoryClickHistory::EMPTY;
    history.entries[0] = Some(InventoryClickEntry {
        key: InventoryClickKey {
            base_state: 0,
            action: InventoryClickAction::Transaction(InventoryAction::QuickMove { slot: 1 }),
            owned_slots: 41,
            slots: [None; MAXIMUM_OWNED_INVENTORY_SLOTS],
            cursor: Some(cursor),
            controlled: None,
        },
        published_state: 0,
    });
    history.length = 1;
    *peer.state.inventory_clicks = history;
    peer.state.inventory_drag = Some(InventoryDrag {
        policy: DistributionPolicy::EvenEach,
        targets: DistributionTargets::EMPTY,
        inventory_revision: 0,
        wire_state: 0,
        cursor,
        started_tick: 0,
        controlled: None,
    });
}
fn spawn(ground: &mut GroundItems, stack: Stack) -> Result<GroundItem, String> {
    match ground
        .prepare_spawn(ground.revision(), BlockPos { x: 0, y: 1, z: 0 }, stack, 0)
        .map_err(show)?
        .commit()
    {
        GroundChange::Spawned(item) => Ok(item),
        _ => Err("spawn change".into()),
    }
}
fn make_visible(peer: &mut SharedPeerProtocol, item: GroundItem) -> Result<(), String> {
    peer.prepare_spawn_output(item, &ENTITIES, None)
        .map_err(show)?
        .commit();
    assert_eq!(ids(&drain(peer)?), vec![0, 1, 0x65, 0]);
    Ok(())
}
fn policy() -> Result<PickupPolicy, String> {
    PickupPolicy::new(
        ChunkPos { x: 0, z: 0 },
        0,
        8,
        1.5,
        InventoryLayout::player_custody(),
        41,
    )
    .map_err(show)
}
fn pickup_fixture(
    partial: bool,
) -> Result<
    (
        Actors,
        InventorySession,
        GroundItems,
        PickupIntent,
        SharedPeerProtocol,
        SharedPeerProtocol,
    ),
    String,
> {
    let mut inventory = inventory()?;
    inventory
        .set_slot(0, Some(Stack::new(ItemId(102), 63).map_err(show)?))
        .map_err(show)?;
    if partial {
        for slot in 1..36 {
            inventory
                .set_slot(slot, Some(Stack::new(ItemId(102), 64).map_err(show)?))
                .map_err(show)?;
        }
    }
    let cursor = Some(Stack::new(ItemId(103), 2).map_err(show)?);
    let mut collector = peer(3, &inventory, cursor)?;
    let mut observer = peer(4, &inventory, None)?;
    let mut actors = Actors::new(ActorLimits {
        maximum_actors: 1,
        maximum_inventory_slots: 41,
        maximum_stack_count: 64,
    })
    .map_err(show)?;
    let actor = actors
        .admit(ActorState {
            position: BlockPos { x: 0, y: 1, z: 0 },
            inventory,
        })
        .map_err(show)?;
    let menu = InventorySession::with_cursor(cursor);
    let mut ground = GroundItems::new(8, 1024).map_err(show)?;
    let item = spawn(&mut ground, Stack::new(ItemId(102), 5).map_err(show)?)?;
    make_visible(&mut collector, item)?;
    make_visible(&mut observer, item)?;
    let intent = PickupIntent {
        actor,
        actor_revision: 0,
        menu_revision: 0,
        ground_revision: ground.revision(),
        item_id: item.id,
        expected_stack: item.stack,
    };
    Ok((actors, menu, ground, intent, collector, observer))
}

#[test]
fn positive_drop_guards_own_exact_spawn_and_initiator_inventory_only() -> Result<(), String> {
    let mut ground = GroundItems::new(8, 64).map_err(show)?;
    let tool = Stack::tool(ItemId(106), ToolWear::new(3, 11).map_err(show)?);
    let candidate = inventory()?;
    let cursor = Some(Stack::new(ItemId(103), 2).map_err(show)?);
    let mut initiator = peer(3, &candidate, cursor)?;
    let mut observer = peer(4, &candidate, None)?;
    seed_history_and_drag(&mut initiator, cursor.ok_or("cursor")?);
    seed_history_and_drag(&mut observer, cursor.ok_or("cursor")?);
    let staged = ground
        .prepare_spawn(0, BlockPos { x: 0, y: 1, z: 0 }, tool, 40)
        .map_err(show)?;
    let GroundChange::Spawned(item) = staged.change() else {
        return Err("spawn preview".into());
    };
    assert_eq!(item.available_at, 40);
    let before_initiator = state(&initiator);
    let before_observer = state(&observer);
    let (a_bytes, b_bytes) = {
        let a = initiator
            .prepare_spawn_output(item, &ENTITIES, Some((&candidate, cursor)))
            .map_err(show)?;
        let b = observer
            .prepare_spawn_output(item, &ENTITIES, None)
            .map_err(show)?;
        let a_bytes: Vec<_> = a
            .plan
            .packets()
            .iter()
            .map(|p| (p.id(), p.bytes().to_vec()))
            .collect();
        let b_bytes: Vec<_> = b
            .plan
            .packets()
            .iter()
            .map(|p| (p.id(), p.bytes().to_vec()))
            .collect();
        drop((a, b));
        (a_bytes, b_bytes)
    };
    assert_eq!(state(&initiator), before_initiator);
    assert_eq!(state(&observer), before_observer);
    let a = initiator
        .prepare_spawn_output(item, &ENTITIES, Some((&candidate, cursor)))
        .map_err(show)?;
    let b = observer
        .prepare_spawn_output(item, &ENTITIES, None)
        .map_err(show)?;
    assert_eq!(
        a.plan
            .packets()
            .iter()
            .map(|p| (p.id(), p.bytes().to_vec()))
            .collect::<Vec<_>>(),
        a_bytes
    );
    assert_eq!(
        b.plan
            .packets()
            .iter()
            .map(|p| (p.id(), p.bytes().to_vec()))
            .collect::<Vec<_>>(),
        b_bytes
    );
    staged.commit();
    a.commit();
    b.commit();
    assert!(initiator.item_visible(GENERATION, item.id).map_err(show)?);
    assert!(observer.item_visible(GENERATION, item.id).map_err(show)?);
    assert_eq!(initiator.state.inventory_state, 1);
    assert_eq!(observer.state.inventory_state, 0);
    assert_eq!(initiator.state.inventory_clicks.length, 0);
    assert_eq!(observer.state.inventory_clicks.length, 1);
    assert!(initiator.state.inventory_drag.is_none());
    assert!(observer.state.inventory_drag.is_none());
    let a = drain(&mut initiator)?;
    let b = drain(&mut observer)?;
    assert_eq!(ids(&a), vec![0x12, 0, 1, 0x65, 0]);
    assert_eq!(ids(&b), vec![0, 1, 0x65, 0]);
    assert_eq!(
        &a[1..]
            .iter()
            .map(|p| (p.id(), p.bytes()))
            .collect::<Vec<_>>(),
        &b.iter().map(|p| (p.id(), p.bytes())).collect::<Vec<_>>()
    );
    let expected = ironleaf_java::item_entities::encode(
        ironleaf_java::item_entities::ItemEntityPacket::Stack {
            id: 17,
            stack: profile()?
                .project(Some(tool))
                .map_err(show)?
                .ok_or("tool projection")?,
        },
        128,
    )
    .map_err(show)?;
    assert_eq!(b[2].bytes(), expected);
    assert_eq!(ground.items()[0].stack, tool);
    Ok(())
}

#[test]
fn actual_partial_and_full_pickup_keep_observer_inventory_private_and_collector_identity_exact()
-> Result<(), String> {
    for partial in [false, true] {
        let (mut actors, mut menu, mut ground, intent, mut collector, mut observer) =
            pickup_fixture(partial)?;
        let cursor = menu.cursor();
        let candidate =
            prepare_ground_pickup(&mut actors, &mut menu, &mut ground, intent, policy()?)
                .map_err(show)?;
        let report = candidate.report();
        assert_eq!(report.removed.count(), if partial { 1 } else { 5 });
        let a = collector
            .prepare_pickup_output(
                report,
                3,
                &ENTITIES,
                Some((candidate.preview_inventory(), cursor)),
            )
            .map_err(show)?;
        let b = observer
            .prepare_pickup_output(report, 3, &ENTITIES, None)
            .map_err(show)?;
        candidate.commit();
        a.commit();
        b.commit();
        assert_eq!(menu.cursor(), cursor);
        assert_eq!(collector.state.inventory_state, 1);
        assert_eq!(observer.state.inventory_state, 0);
        assert_eq!(
            collector
                .item_visible(GENERATION, intent.item_id)
                .map_err(show)?,
            partial
        );
        assert_eq!(
            observer
                .item_visible(GENERATION, intent.item_id)
                .map_err(show)?,
            partial
        );
        let a = drain(&mut collector)?;
        let b = drain(&mut observer)?;
        assert_eq!(
            ids(&a),
            if partial {
                vec![0, 0x12, 0x65, 0]
            } else {
                vec![0, 0x12, 0x7f, 0x4e, 0]
            }
        );
        assert_eq!(
            ids(&b),
            if partial {
                vec![0, 0x65, 0]
            } else {
                vec![0, 0x7f, 0x4e, 0]
            }
        );
        assert!(!ids(&b).contains(&0x12));
        if partial {
            assert_eq!(ground.items()[0].id, intent.item_id);
            assert_eq!(ground.items()[0].stack.count(), 4);
            assert_eq!(a[2].bytes(), b[1].bytes());
        } else {
            assert!(ground.items().is_empty());
            let payload = b[1].bytes();
            let (id, n) = ironleaf_wire::primitive::decode_varint(payload).map_err(show)?;
            let (entity, m) =
                ironleaf_wire::primitive::decode_varint(&payload[n..]).map_err(show)?;
            assert_eq!(id, 17);
            assert_eq!(entity, 3); // Not observer entity4.
            assert_eq!(&payload[n + m..], &[5]);
            assert!(
                observer
                    .prepare_pickup_output(report, 3, &ENTITIES, None)
                    .is_err()
            );
        }
    }
    Ok(())
}

#[test]
fn later_recipient_refusal_drops_all_prior_pickup_preparations_unchanged() -> Result<(), String> {
    let (mut actors, mut menu, mut ground, intent, mut collector, mut observer) =
        pickup_fixture(false)?;
    let source = ground.try_snapshot().map_err(show)?;
    let inventory = actors.view(intent.actor).map_err(show)?.inventory.clone();
    let menu_before = menu.clone();
    let plan = crate::peer_publication::PacketPlan::selected(0, observer.limits).map_err(show)?;
    observer
        .prepare_shared_publication(GENERATION, plan)
        .map_err(show)?
        .publish();
    let a_before = state(&collector);
    let b_before = state(&observer);
    {
        let candidate =
            prepare_ground_pickup(&mut actors, &mut menu, &mut ground, intent, policy()?)
                .map_err(show)?;
        let a = collector
            .prepare_pickup_output(
                candidate.report(),
                3,
                &ENTITIES,
                Some((
                    candidate.preview_inventory(),
                    candidate.report().inventory.cursor,
                )),
            )
            .map_err(show)?;
        assert!(matches!(
            observer.prepare_pickup_output(candidate.report(), 3, &ENTITIES, None),
            Err(SharedPeerError::Busy)
        ));
        drop((a, candidate));
    }
    assert_eq!(state(&collector), a_before);
    assert_eq!(state(&observer), b_before);
    assert_eq!(ground.try_snapshot().map_err(show)?, source);
    assert_eq!(
        actors.view(intent.actor).map_err(show)?.inventory,
        &inventory
    );
    assert_eq!(menu, menu_before);
    drain(&mut observer)?;
    let candidate = prepare_ground_pickup(&mut actors, &mut menu, &mut ground, intent, policy()?)
        .map_err(show)?;
    let a = collector
        .prepare_pickup_output(
            candidate.report(),
            3,
            &ENTITIES,
            Some((
                candidate.preview_inventory(),
                candidate.report().inventory.cursor,
            )),
        )
        .map_err(show)?;
    let b = observer
        .prepare_pickup_output(candidate.report(), 3, &ENTITIES, None)
        .map_err(show)?;
    candidate.commit();
    a.commit();
    b.commit();
    assert!(ground.items().is_empty());
    assert!(
        !collector
            .item_visible(GENERATION, intent.item_id)
            .map_err(show)?
    );
    Ok(())
}

#[test]
fn retained_visibility_requires_owned_queue_and_refuses_stale_duplicate_collision_and_overflow()
-> Result<(), String> {
    let mut ground = GroundItems::new(8, 64).map_err(show)?;
    let item = spawn(&mut ground, Stack::new(ItemId(102), 5).map_err(show)?)?;
    let mut peer = peer(3, &inventory()?, None)?;
    assert!(!peer.item_visible(GENERATION, item.id).map_err(show)?);
    assert!(matches!(
        peer.item_visible(GENERATION + 1, item.id),
        Err(SharedPeerError::StaleGeneration)
    ));
    assert!(matches!(
        peer.prepare_item_output(GENERATION + 1),
        Err(SharedPeerError::StaleGeneration)
    ));
    let before = state(&peer);
    drop(
        peer.prepare_spawn_output(item, &ENTITIES, None)
            .map_err(show)?,
    );
    assert_eq!(state(&peer), before);
    assert!(!peer.item_visible(GENERATION, item.id).map_err(show)?);
    // This ID would collide with the OTHER associated resident, not this peer.
    assert!(peer.prepare_spawn_output(item, &[3, 17], None).is_err());
    assert!(
        peer.prepare_spawn_output(
            GroundItem {
                id: i32::MAX as u64,
                ..item
            },
            &ENTITIES,
            None
        )
        .is_err()
    );
    assert_eq!(state(&peer), before);
    peer.prepare_spawn_output(item, &ENTITIES, None)
        .map_err(show)?
        .commit();
    let queued = state(&peer);
    assert!(matches!(
        peer.prepare_spawn_output(item, &ENTITIES, None),
        Err(SharedPeerError::Busy)
    ));
    assert_eq!(state(&peer), queued);
    drain(&mut peer)?;
    let visible = state(&peer);
    assert!(peer.prepare_spawn_output(item, &ENTITIES, None).is_err());
    assert_eq!(state(&peer), visible);
    peer.output_publication = u64::MAX;
    let before = state(&peer);
    assert!(matches!(
        peer.prepare_spawn_output(GroundItem { id: 2, ..item }, &ENTITIES, None),
        Err(SharedPeerError::CounterOverflow)
    ));
    assert_eq!(state(&peer), before);
    assert_eq!(ground.items(), &[item]);
    Ok(())
}

#[test]
fn item_inventory_codec_state_and_visibility_capacity_refusals_do_not_publish() -> Result<(), String>
{
    let candidate = inventory()?;
    let mut peer = peer(3, &candidate, None)?;
    let item = GroundItem {
        id: 1,
        position: BlockPos { x: 0, y: 1, z: 0 },
        stack: Stack::new(ItemId(102), 5).map_err(show)?,
        available_at: 40,
    };
    peer.state.inventory_state = i32::MAX;
    let before = state(&peer);
    assert!(matches!(
        peer.prepare_spawn_output(item, &ENTITIES, Some((&candidate, None))),
        Err(SharedPeerError::CounterOverflow)
    ));
    assert_eq!(state(&peer), before);
    peer.state.inventory_state = 0;
    peer.limits.maximum_payload_bytes = 1;
    let before = state(&peer);
    assert!(
        peer.prepare_spawn_output(item, &ENTITIES, Some((&candidate, None)))
            .is_err()
    );
    assert_eq!(state(&peer), before);
    peer.limits.maximum_payload_bytes = 512;
    // Each synthetic visibility entry is committed with its actual bounded
    // spawn queue, then drained; no raw visibility mutation is used.
    for id in 1..=256 {
        peer.prepare_spawn_output(GroundItem { id, ..item }, &ENTITIES, None)
            .map_err(show)?
            .commit();
        drain(&mut peer)?;
    }
    assert_eq!(peer.visible.len(), 256);
    let before = state(&peer);
    assert!(
        peer.prepare_spawn_output(GroundItem { id: 257, ..item }, &ENTITIES, None)
            .is_err()
    );
    assert_eq!(state(&peer), before);
    Ok(())
}
