# Bounded private first-playtest acceptance checklist

Current source handoff: M87_PLAY_DISCONNECT_FACTS_AND_SOURCE_HANDOFF.md.
This checklist records remaining gates, not release/runtime readiness.

- [x] User accepts a disposable first-test world; crash/failed terminal save can
  lose recent uncommitted edits (2026-10-12: "yeah thats fine for the test world").
  Stronger durability redesign is not required before this test. Preserve legacy
  world and existing honest save-failure/reconciliation reporting. No saved
  player progression or recovered-memory guarantee.
- [ ] Native runtime: supported platform resolution of existing blocked exact-pin
  qualification, followed by reviewed bounded execution by its owner. No reroute.
- [ ] Host access: parent’s authorized existing-PC read-only inspection; actual
  worker/I/O containment, capacity and whole thirty-second watchdog support.
- [ ] Image inputs: approved private native3.5.9/hash/license/notice bundle delivery
  in prepared repository-root build context; GitHub checkout alone lacks them.
- [ ] Registry acquisition: supported container DNS/registry access or approved
  exact pinned offline dependency inputs, without network/security workarounds.
- [ ] Exact resulting image/runtime/client evidence and parent-coordinated gates
  before admission or cutover; user performs interactive gameplay.

Admission remains closed. No source policy choice authorizes native/TLS execution,
listeners, live authentication, public publication, deployment, new resources or
legacy-volume changes. Existing backup/rollback decisions remain unresolved.
