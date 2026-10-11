## Description

M22 adds a bounded host-issued player-key/actor registry with private owner/generation tokens and explicit revoke/disconnect. A bound intent FIFO resolves each token against current bindings and actor custody immediately before dispatch, preventing old queued requests from using reconnect grants or restored/reused actors. An original ID2 frame admits operation fields only; token/revision come separately from the trusted host. No parsed identity establishes authority and LoginGate remains blocked.

Whole work rejection preserves pending state. Accepted individual failures consume intent and conservative credits; earlier successful effects remain. Registry revocation occurs before synchronous advance and does not interrupt or undo accepted batches. M20 direct handles remain trusted internal work. M21 original persistence is separately published; no cross-record atomicity or Minecraft save/gameplay compatibility is claimed.

## Validation

Independent source reviews, formatting, offline all-target compilation, --no-run fixture linking and Clippy passed.298 authored functions,297 Windows-enabled and one Unix-only source. Fourteen new fixture bodies compiled and never executed. No runtime/filesystem/network/auth/crypto/provider operations, credentials, installs, new dependencies, deployment or PR opening. Main/review and old fork preserved; parent owns Railway and human owns PR opening/runtime acceptance.

> This description was drafted by an AI agent (Codex, GPT-6).
