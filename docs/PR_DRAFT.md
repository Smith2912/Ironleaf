## Description

Original Rust Ironleaf replacement in an isolated branch. Nine library crates
separate bounded wire/NBT, opt-in Java candidate state, world/simulation and storage;
the old main/review fork and Railway baseline remain preserved.

M14 bounds connection admission, generation handles, logical buffer reservations
and shared sweep work. Full-cycle starts rotate; close/cancel/retire keep explicit
transport custody. M15 adds pure borrowed login payload codecs for eleven relayed
layouts, fixed sixteen-property storage and counted bounded payload writers. A
separate LoginGate returns an untrusted hello claim then stops at AuthenticationBlocked.
There is no bypass, authenticated-success, security installation or configuration
transition; existing status transport still rejects login.

Field/resource caps, derived-source provenance and unvalidated semantic boundaries
are explicit. Parent endpoint metadata and historical crypto mechanics document
remaining host/service/identity/negotiation evidence; they authorize no auth traffic.
No imported game implementation/data, full release profile or deployment is supplied.

## Validation

Four-team source review; formatting, offline two-job all-target compilation,
--no-run linking and clippy passed.217 authored test functions,216 Windows enabled;
one Unix-only fixture source-reviewed. Eleven new codec plus three gate fixtures
compiled and never executed. No tests, callbacks, crypto/auth requests, credentials,
sockets/server/client/oracle/gameplay, filesystem scenarios, installs, dependencies,
deployment, merges or agent PRs. Human owns PR opening and runtime acceptance.

Logical reservations are not exact heap/time quotas. Fairness/liveness, Java26.3
compatibility, authenticated identity and security negotiation remain unverified.
Next authenticated slice needs reviewed cryptographic/service/identity binding and
exact modern activation ordering; online-mode security stays fail-closed. This
replacement must not deploy over the old baseline or merge as routine fork cleanup.

> This description was drafted by an AI agent (Codex, GPT-6).
