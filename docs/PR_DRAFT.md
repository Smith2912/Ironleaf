## Description

M23 adds an opt-in experimental Java status-only executable using existing bounded candidate/stream/driver/connection owners and standard-library nonblocking TCP. It defaults disabled, requires a literal loopback bind, caps live connections/work/buffers and uses absolute connection expiry plus timed admission-stop/grace/cancellation. Status explicitly identifies Experimental Ironleaf; login/transfer are closed and no authentication/gameplay handler is enabled.

The actual binary and eight prospective fixture bodies compile, but no socket or runtime was exercised. Grace continues input/output on existing connections; Ctrl+C remains OS termination. Logical resource/deadline bounds do not establish physical memory, wall time, client interoperability or gameplay compatibility. Future user-run command and limitations are in M23_STATUS_HOST.md.

## Validation

Four-team source review, formatting, offline two-job all-target compilation, --no-run linking, Clippy and actual binary build passed.306 authored functions,305 Windows-enabled and one Unix-only source; eight new bodies never executed. No installs/external dependencies/credentials/socket binding/server/client/auth/provider/FS scenarios/Railway/deployment/merge/PR opening. Main, review and old fork preserved. M24 recovery proposal will be published separately.

> This description was drafted by an AI agent (Codex, GPT-6).
