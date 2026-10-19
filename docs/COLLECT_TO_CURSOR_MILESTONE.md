# Controlled collect-to-cursor

This followup adds an original multi-slot inventory transaction and connects
mode6 to it. It reuses the existing inventory, cursor, actor guard, resource
conservation ledger, semantic prediction history and v3 saved custody.

## Supported role policy

Canonical buttons0/1 select forward/reverse order. The trigger must be an owned
slot. A nonempty cursor and an empty trigger collect compatible stacks, first
partial sources and then full sources, up to the cursor item's own capacity.
Empty/full cursors and occupied owned triggers are valid no-ops. No-op commands
retain the existing accepted-command revision and replay discipline.

Forward order is the player menu order of admitted roles: four crafting-input
custody slots, ordinary storage, hotbar, offhand. Reverse inverts that complete
order in each pass. Every owned role in the original model already permits
pickup and placement; this collection uses that explicit policy. Result0,
armor5..8, outside slots and arbitrary slot callbacks remain unsupported.
Crafting inputs hold items only. No recipe, result, equipment or item-use effect
is introduced. Cursor origin is preserved for the existing close transaction.

Counts come exclusively from server-owned stacks. Item identity includes
complete supported wear. Material capacities8/64 and tool capacity1 come from
the admitted profile. Collection cannot manufacture, combine or repair tools.
All candidates obey the existing bounded staging and revision checks.

## Publication and input sequencing

The host requires exact complete changed-slot and carried predictions even at
the current inventory state. Client claims cannot install contents. Future,
unknown, expired or replayed bases retain the original refusal policy. A recent
issued base can continue its bounded semantic history for immediate pipeline
inputs; the same collection cannot acquire a second effect through replay.

The complete inventory snapshot is prepared before committing slots, cursor,
actor/menu/resource revisions or history. Failed preparation retains custody
and retry intent. A later socket-write failure retains the committed ownership
for terminal handback, rather than restoring duplicated source stacks.

A collect input received during an active drag interrupts it through an
authoritative correction and does not collect on that input. Output preparation
failure retains the gesture. A later fresh collect can proceed. Pending movement
correction, deferred close, loading and authentication keep their existing gates.

## Finite reference and limits

The fact-only relay `collect-cursor-control-facts-70d65961.json` is held outside
the product tree, SHA256
`df92e2523708919dd1b96eddf886d71ef1041fd245159fdf700238e077b67932`.
It verifies four retained private26.3 files at reference pin
`70d6596173e53d4191e0b815ccc6f1af45bda098`, against recorded Git blobs before
reading. No implementation, body, generated registry data or asset is imported.

Finite anchors: ContainerInput9-14 identifies mode6;
AbstractContainerMenu617-638 establishes trigger/cursor conditions, directional
menu order and two passes;860-864 describes compatible components/count;
Slot97-124 and160-161 condition partial removal on pickup/placement permission;
InventoryMenu171-174 excludes the result container. AbstractContainerMenu471-476
separates drag interruption from collection on that input.

Those facts do not qualify arbitrary armor/crafting callbacks, equipment effects,
all normal client button choices, upstream reference validation or universal
vanilla inventory parity. Restricting to the existing owned role policy and
canonical buttons is explicit. Original simulated/model/framed tests and v3
reprojection are separate from real Minecraft-client acceptance. Full immutable
tests, lint, release build and independent review remain qualification gates.

The deployed ba5 build, service settings and physical temporary save are
preserved. No merge, deployment, save migration or reference execution occurs
merely because source checks pass. Exact world-generation parity remains a
separate unfinished goal with zero genuine comparison fixtures.
