## Description

Original Rust Ironleaf foundation on an isolated rewrite branch; nine library crates
separate bounded wire/NBT parsing, candidate Java state, world/simulation and original
storage. The old main/review fork and Railway baseline remain preserved.

M12 owns bounded fragmented/coalesced input and acknowledged queued output around
the opt-in status candidate. M13 adds a socket-free callback driver with initialized
read scratch, shared processing credits, independent read/write operation/byte caps,
clamped spans, directional Pending suppression and exact partial-front acknowledgement.
Normal EOF/pong drains; malformed/fault closure drops owned queues without retracting
prior accepted input or externally acknowledged bytes. No duplicate consumption or
implicit I/O loop, listener, timer or server process is introduced.

JAVA_CONNECTION_ROADMAP maps the concrete original login/configuration/play packet,
reviewed authentication/crypto/service/compression and lawful registry/data dependencies.
Derived candidate provenance and original strict matching/ordering/echo/close policies
remain explicit. No implementation/data is imported and no full release profile enabled.

## Validation

Four-team source review completed without a blocker. Nine crates,193 authored test
functions,192 Windows-enabled compile/link with --no-run; one Unix-only fixture remains
source-only. Formatting, offline two-job all-target compilation and clippy passed.
No tests, callbacks, sockets, servers/clients/oracle, filesystem scenarios or operator
actions executed. No installs, dependencies, deployments, main merges or agent-opened
PRs. Human opens PRs and owns runtime acceptance. M12 separately published before M13.

Callback truthfulness/nonblocking behavior and actual OS/network semantics remain
unverified. Login/configuration/play, authentication, compression/encryption, registries,
worldgen and player physics are absent. Next transport gate is bounded fair connection
ownership and then separately authorized socket integration. This candidate replacement
must not deploy over the baseline or merge as routine fork cleanup.

> This description was drafted by an AI agent (Codex, GPT-6).
