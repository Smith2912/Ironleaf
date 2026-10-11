# M38 body-aware mixed actor intents

Original envelope ID2 admits the existing exact thirteen-byte Move or Transfer
payload. Token and expected actor revision are separate host arguments. Parse
completion and queue acknowledgement establish no identity, permission or actor
effect. Incomplete, malformed, wrong-envelope and full-queue input preserves
pending contents and returns no consumed-byte acknowledgement. Coalescing admits
only the first complete frame.

The bounded mixed queue uses M37's independent pending/dispatch and five shared
work caps, checked before any effect even on an empty dispatch. Actual result
reservation and request credit precede serial dispatch. Move uses the same M36
capture/apply helper and ledger; Transfer consumes one authority query, resolves
the live binding and validates the supplied actor revision and inventory fields.
Transfer performs no geometry query, changes no position/world and cannot silently
refresh motion credits or expected revisions.

Each serial row retains the complete original BoundIntent, original index,
dispatch step, current aggregate actor revision/world step and outcome or inline
error custody. Earlier commits survive later failures. Failed move application
retains its private proposal for explicit bounded retry; a failed transfer has
no candidate owner to discard. Cancellation returns a Drain of unexecuted intents
and retains capacity; dropping it cancels remaining intents without owner effects.

Eight independently authored prospective bodies cover move-transfer-move exact
successors, stale movement and late collision after a committed transfer, invalid
transfer followed by valid motion, shared authority/world/actor depletion and
retry, whole refusal/cancellation/revocation/empty, fragmented and malformed
framing, full admission and coalesced host-bound field preservation. They are
source-only: no helper, filesystem scenario, geometry, test, compiler, provider,
callback, executable or network is run by this team. These policies add no
Minecraft packet, authentication, vanilla inventory/physics or disk transaction.
