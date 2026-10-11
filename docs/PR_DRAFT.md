## Description

M18 connects bounded original terrain jobs to resident world custody and queued
simulation. Admission rejects duplicate positions and job backpressure. Private
staging charges conservative sample/draw credits; explicit commit rechecks world
and host capacity, retaining the stage on failure. Cancellation discards private
work only and never unloads committed residents. Private nonwrapping process-local
tokens reject stale and foreign jobs. Failed construction/finish returns the owner.

Mutable session access reports cancellation of remaining jobs before lifecycle
changes. A bounded resident command FIFO and original frame adapter then route
ordered edits through existing session steps. Whole-step rejection retains intent;
accepted per-command conflicts/failures are consumed without batch rollback.
No vanilla terrain, player physics, packet mapping, async fairness or Java26.3
compatibility is claimed. Authentication stays blocked.

## Validation

Independent source reviews, formatting, offline two-job all-target compilation,
--no-run test-source linking and clippy passed.253 authored fixture bodies,
252 Windows-enabled; one Unix-only source. Fourteen new fixture bodies compiled
and never executed. No runtime/test/helper/provider/auth/crypto/network/filesystem
scenarios, installs, new dependencies, credentials or deployment. Main/review/old
fork/Railway remain preserved. Human owns PR opening and runtime acceptance.
Exact auth/configuration/play and lawful game-data evidence remain unresolved;
current original development can continue without another generic proceed.

> This description was drafted by an AI agent (Codex, GPT-6).
