//! Source draft: preserved private peer-history and reservation checks.
use super::*;
use crate::peer_publication::{EncodedPacket, PacketPlan};
use ironleaf_java::gameplay_inventory::InventoryLimits;

#[test]
fn private_inventory_reservation_drops_or_publishes_exact_peer_state() -> Result<(), String> {
    let cursor = Stack::new(ItemId(23), 2).map_err(|e| format!("{e:?}"))?;
    let mut peer = PeerState {
        inventory_state: 3,
        inventory_clicks: InventoryClickHistoryOwner::try_new().map_err(|e| format!("{e:?}"))?,
        inventory_drag: Some(InventoryDrag {
            policy: DistributionPolicy::EvenEach,
            targets: DistributionTargets::EMPTY,
            inventory_revision: 7,
            wire_state: 3,
            cursor,
            started_tick: 0,
            controlled: None,
        }),
        outbox: [EncodedPacket::EMPTY; 8],
        queued: 0,
        last_refusal: None,
        last_refusal_request: None,
        refusals: 0,
    };
    let limits = InventoryLimits {
        maximum_payload_bytes: 512,
    };
    let mut history = InventoryClickHistory::EMPTY;
    history.entries[0] = Some(InventoryClickEntry {
        key: InventoryClickKey {
            base_state: 3,
            action: InventoryClickAction::Transaction(InventoryAction::QuickMove { slot: 1 }),
            owned_slots: 41,
            slots: [None; MAXIMUM_OWNED_INVENTORY_SLOTS],
            cursor: Some(cursor),
            controlled: None,
        },
        published_state: 4,
    });
    history.length = 1;
    let plan = PacketPlan::selected(2, limits).map_err(|e| format!("{e:?}"))?;
    let packet = plan.packets()[0];
    drop(peer.reserve(plan).map_err(|e| format!("{e:?}"))?);
    assert_eq!(peer.inventory_state, 3);
    assert_eq!(peer.queued, 0);
    assert_eq!(peer.inventory_clicks.length, 0);
    assert!(peer.inventory_drag.is_some());
    let plan = PacketPlan::selected(2, limits).map_err(|e| format!("{e:?}"))?;
    let mut reserved = peer.reserve(plan).map_err(|e| format!("{e:?}"))?;
    *reserved.peer.inventory_clicks = history;
    reserved.inventory_transition = Some((4, false));
    reserved.publish();
    assert_eq!(peer.inventory_state, 4);
    assert_eq!(peer.queued, 1);
    assert_eq!(peer.outbox[0].id, packet.id);
    assert_eq!(peer.outbox[0].as_bytes(), packet.as_bytes());
    assert_eq!(
        format!("{:?}", *peer.inventory_clicks),
        format!("{history:?}")
    );
    assert!(peer.inventory_drag.is_none());
    let plan = PacketPlan::selected(2, limits).map_err(|e| format!("{e:?}"))?;
    assert!(matches!(
        peer.reserve(plan),
        Err(PeerStateError::OutputPending)
    ));
    assert_eq!(peer.inventory_state, 4);
    Ok(())
}

#[test]
fn replay_owner_bounds_by_value_layout_and_reserves_fallibly_before_use() -> Result<(), String> {
    // GameplaySlice remains host-owned; retain its size assertion in host tests.
    assert!(std::mem::size_of::<InventoryClickHistoryOwner>() <= 3 * std::mem::size_of::<usize>());
    assert!(matches!(
        InventoryClickHistoryOwner::try_with_reservation(usize::MAX),
        Err(PeerStateError::AllocationCapacity)
    ));
    let mut history = InventoryClickHistoryOwner::try_new().map_err(|e| format!("{e:?}"))?;
    assert_eq!(history.stored.len(), 1);
    let pointer = history.stored.as_ptr();
    let capacity = history.stored.capacity();
    let expected = format!("{:?}", InventoryClickHistory::EMPTY);
    assert_eq!(format!("{history:?}"), expected);
    let mut staged = *history;
    for index in 0..MAXIMUM_PIPELINED_INVENTORY_CLICKS {
        let mut slots = [None; MAXIMUM_OWNED_INVENTORY_SLOTS];
        slots[index] = Some(Stack::tool(
            ItemId(1037),
            ironleaf_sim::inventory::ToolWear::new(index as u32, 131)
                .map_err(|e| format!("{e:?}"))?,
        ));
        staged.entries[index] = Some(InventoryClickEntry {
            key: InventoryClickKey {
                base_state: 0,
                action: InventoryClickAction::Transaction(InventoryAction::QuickMove {
                    slot: index,
                }),
                owned_slots: MAXIMUM_OWNED_INVENTORY_SLOTS as u8,
                slots,
                cursor: None,
                controlled: None,
            },
            published_state: index as i32 + 1,
        });
    }
    staged.length = MAXIMUM_PIPELINED_INVENTORY_CLICKS;
    assert_eq!(history.length, 0);
    let last = staged.entries[MAXIMUM_PIPELINED_INVENTORY_CLICKS - 1].ok_or("full candidate")?;
    let complete = format!("{staged:?}");
    *history = staged;
    assert_eq!(history.length, MAXIMUM_PIPELINED_INVENTORY_CLICKS);
    assert!(history.contains(last.key));
    assert_eq!(format!("{history:?}"), complete);
    *history = InventoryClickHistory::EMPTY;
    assert_eq!(history.stored.as_ptr(), pointer);
    assert_eq!(history.stored.capacity(), capacity);
    assert_eq!(format!("{history:?}"), expected);
    Ok(())
}
