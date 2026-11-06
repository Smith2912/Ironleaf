//! Unregistered source draft: synthetic public peer-custody checks only.
//! Not a client, network, authentication, persistence, or wire qualification test.
use ironleaf_integration::peer_inventory::{
    BlockProjection, HostPeerInitialization, HostPeerProtocol, HostPublicationError,
    PlacementInventory,
};
use ironleaf_java::{
    gameplay::{self, ClientboundGameplay, GameplayLimits},
    gameplay_inventory::{
        self, ContainerContent, ContainerSlot, InventoryLimits, InventoryPayload,
    },
};

fn show(error: impl core::fmt::Debug) -> String {
    format!("{error:?}")
}
fn inventory_limits() -> InventoryLimits {
    InventoryLimits {
        maximum_payload_bytes: 512,
    }
}
fn gameplay_limits() -> GameplayLimits {
    GameplayLimits {
        maximum_payload_bytes: 64,
    }
}
fn content() -> ContainerContent {
    ContainerContent {
        state_id: 4,
        slots: [None; 46],
        carried: None,
    }
}
fn new_peer() -> Result<HostPeerProtocol, String> {
    HostPeerInitialization::reserve(None)
        .expect("history")
        .initial_player(content(), inventory_limits(), gameplay_limits())
        .map_err(show)
}
fn drain_initial(peer: &mut HostPeerProtocol) -> Result<(), String> {
    let first = peer.pop_output().ok_or("missing initial content")?;
    assert_eq!(
        gameplay_inventory::decode_inventory_payload(
            first.id,
            first.as_bytes(),
            inventory_limits()
        )
        .map_err(show)?,
        InventoryPayload::Content(content())
    );
    let second = peer.pop_output().ok_or("missing selected slot")?;
    assert_eq!(
        gameplay_inventory::decode_inventory_payload(
            second.id,
            second.as_bytes(),
            inventory_limits()
        )
        .map_err(show)?,
        InventoryPayload::Selected(0)
    );
    assert!(peer.pop_output().is_none());
    Ok(())
}

#[test]
fn initial_busy_drop_and_selected_publication_preserve_peer_custody() -> Result<(), String> {
    let mut peer = new_peer()?;
    assert_eq!(peer.inventory_state(), 4);
    assert_eq!(peer.queued_outputs(), 2);
    assert!(matches!(
        peer.prepare_selected(2, inventory_limits()),
        Err(HostPublicationError::OutputPending)
    ));
    assert_eq!(peer.queued_outputs(), 2);
    drain_initial(&mut peer)?;
    drop(peer.prepare_selected(2, inventory_limits()).map_err(show)?);
    assert_eq!(peer.queued_outputs(), 0);
    assert_eq!(peer.inventory_state(), 4);
    peer.prepare_selected(2, inventory_limits())
        .map_err(show)?
        .publish();
    let output = peer.pop_output().ok_or("missing selected echo")?;
    assert_eq!(
        gameplay_inventory::decode_inventory_payload(
            output.id,
            output.as_bytes(),
            inventory_limits()
        )
        .map_err(show)?,
        InventoryPayload::Selected(2)
    );
    assert_eq!(peer.inventory_state(), 4);
    Ok(())
}

#[test]
fn empty_motion_and_codec_limit_refusal_leave_peer_unchanged() -> Result<(), String> {
    let mut peer = new_peer()?;
    drain_initial(&mut peer)?;
    assert!(
        peer.prepare_motion_tick(None, None, gameplay_limits())
            .map_err(show)?
            .is_none()
    );
    assert_eq!(peer.queued_outputs(), 0);
    assert_eq!(peer.inventory_state(), 4);
    let invalid = InventoryLimits {
        maximum_payload_bytes: 513,
    };
    assert!(matches!(
        peer.prepare_selected(2, invalid),
        Err(HostPublicationError::Plan(_))
    ));
    assert_eq!(peer.queued_outputs(), 0);
    assert_eq!(peer.inventory_state(), 4);
    Ok(())
}

#[test]
fn placement_consumes_only_selected_plan_and_advances_state_only_on_success() -> Result<(), String>
{
    let mut peer = new_peer()?;
    drain_initial(&mut peer)?;
    let hit = BlockProjection {
        packed_position: 11,
        state_id: 2,
    };
    let success = BlockProjection {
        packed_position: 12,
        state_id: 3,
    };
    let actual = BlockProjection {
        packed_position: 12,
        state_id: 4,
    };
    let slot = || {
        PlacementInventory::Slot(ContainerSlot {
            state_id: 999,
            slot: 36,
            stack: None,
        })
    };
    peer.prepare_placement(
        ironleaf_integration::peer_inventory::PlacementBlocks {
            hit: Some(hit),
            success: Some(success),
            actual: Some(actual),
        },
        slot(),
        slot(),
        gameplay_limits(),
        inventory_limits(),
    )
    .map_err(show)?
    .publish_refusal();
    assert_eq!(peer.inventory_state(), 4);
    for expected in [hit, actual] {
        let output = peer.pop_output().ok_or("missing refusal block")?;
        assert_eq!(
            gameplay::decode_clientbound(output.id, output.as_bytes(), gameplay_limits())
                .map_err(show)?,
            ClientboundGameplay::BlockUpdate {
                packed_position: expected.packed_position,
                state_id: expected.state_id
            }
        );
    }
    let output = peer.pop_output().ok_or("missing refusal slot")?;
    assert_eq!(
        gameplay_inventory::decode_inventory_payload(
            output.id,
            output.as_bytes(),
            inventory_limits()
        )
        .map_err(show)?,
        InventoryPayload::Slot(ContainerSlot {
            state_id: 4,
            slot: 36,
            stack: None
        })
    );
    assert!(peer.pop_output().is_none());
    peer.prepare_placement(
        ironleaf_integration::peer_inventory::PlacementBlocks {
            hit: Some(hit),
            success: Some(success),
            actual: Some(actual),
        },
        slot(),
        slot(),
        gameplay_limits(),
        inventory_limits(),
    )
    .map_err(show)?
    .publish_success();
    assert_eq!(peer.inventory_state(), 5);
    for expected in [hit, success] {
        let output = peer.pop_output().ok_or("missing success block")?;
        assert_eq!(
            gameplay::decode_clientbound(output.id, output.as_bytes(), gameplay_limits())
                .map_err(show)?,
            ClientboundGameplay::BlockUpdate {
                packed_position: expected.packed_position,
                state_id: expected.state_id
            }
        );
    }
    let output = peer.pop_output().ok_or("missing success slot")?;
    assert_eq!(
        gameplay_inventory::decode_inventory_payload(
            output.id,
            output.as_bytes(),
            inventory_limits()
        )
        .map_err(show)?,
        InventoryPayload::Slot(ContainerSlot {
            state_id: 5,
            slot: 36,
            stack: None
        })
    );
    assert!(peer.pop_output().is_none());
    Ok(())
}

#[test]
fn borrowed_placement_content_is_unchanged_on_drop_failure_and_publication() -> Result<(), String> {
    use ironleaf_integration::peer_inventory::PlacementBlocks;
    let mut peer = new_peer()?;
    drain_initial(&mut peer)?;
    let original = content();
    let blocks = PlacementBlocks {
        hit: None,
        success: None,
        actual: None,
    };
    {
        let _prepared = peer
            .prepare_placement(
                blocks,
                PlacementInventory::Content(&original),
                PlacementInventory::Content(&original),
                gameplay_limits(),
                inventory_limits(),
            )
            .map_err(show)?;
    }
    assert_eq!(original, content());
    assert_eq!(peer.inventory_state(), 4);
    assert!(peer.pop_output().is_none());
    assert!(
        peer.prepare_placement(
            blocks,
            PlacementInventory::Content(&original),
            PlacementInventory::Content(&original),
            gameplay_limits(),
            InventoryLimits {
                maximum_payload_bytes: 0
            },
        )
        .is_err()
    );
    assert_eq!(original, content());
    assert_eq!(peer.inventory_state(), 4);
    assert!(peer.pop_output().is_none());
    peer.prepare_placement(
        blocks,
        PlacementInventory::Content(&original),
        PlacementInventory::Content(&original),
        gameplay_limits(),
        inventory_limits(),
    )
    .map_err(show)?
    .publish_refusal();
    assert_eq!(original, content());
    assert_eq!(peer.inventory_state(), 4);
    let refusal = peer.pop_output().ok_or("missing refusal content")?;
    assert_eq!(
        gameplay_inventory::decode_inventory_payload(
            refusal.id,
            refusal.as_bytes(),
            inventory_limits()
        )
        .map_err(show)?,
        InventoryPayload::Content(content())
    );
    assert!(peer.pop_output().is_none());
    peer.prepare_placement(
        blocks,
        PlacementInventory::Content(&original),
        PlacementInventory::Content(&original),
        gameplay_limits(),
        inventory_limits(),
    )
    .map_err(show)?
    .publish_success();
    assert_eq!(original, content());
    assert_eq!(peer.inventory_state(), 5);
    let output = peer.pop_output().ok_or("missing placement content")?;
    let mut expected = content();
    expected.state_id = 5;
    assert_eq!(
        gameplay_inventory::decode_inventory_payload(
            output.id,
            output.as_bytes(),
            inventory_limits()
        )
        .map_err(show)?,
        InventoryPayload::Content(expected)
    );
    assert!(peer.pop_output().is_none());
    Ok(())
}
