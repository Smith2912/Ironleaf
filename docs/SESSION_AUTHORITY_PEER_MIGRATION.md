# SessionAuthority peer migration

`SessionAuthority` now requires `apply_controlled_peer_inventory` and
`apply_legacy_peer_inventory`. Implementations must perform their existing
admission and mutation checks before forwarding the semantic operation to the
owner. The controlled method takes a `HostPeerProtocol`, a
`ControlledPeerInput` and a `ControlledPeerContext`; the legacy method takes a
peer, its `VisibleItems`, a `LegacyInventoryInput` and a `LegacyWireContext`.
Each returns an authority result containing the corresponding lower transition
or lower error. Preserve both error layers when adapting a caller.

Existing external implementations must implement both methods when updating.
They are required rather than defaulting to a refusal that could silently
disable previously supported inventory operations. These methods do not grant
authentication or establish output delivery.
