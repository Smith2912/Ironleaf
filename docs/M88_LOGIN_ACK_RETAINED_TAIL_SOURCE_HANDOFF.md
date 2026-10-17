# M88 retained Login ACK tail source candidate

Base source is private `1427b04040af77c35c10e3c016ed60e4127bc0c7`.
This candidate is local and unpublished. It does not overlap the separately owned
four production-path replacement drivers. Admission remains closed.

## Defect and bounded correction

The normal native-http session path previously required the decrypted Login
Acknowledged frame to occupy the entire temporary buffer and required no retained
plaintext. A valid client can coalesce that exact two-byte frame with the first
Configuration ClientInformation or CustomPayload frame. The source therefore
rejected valid traffic according to TCP read segmentation rather than packet
boundaries.

`session_pipeline` now decodes exactly one canonical Login Acknowledged prefix
from one bounded 4096-byte native segment and transfers any remaining bytes into
the existing bounded host input buffer. The transferred bytes are charged once
against the host byte budget and are classified before new Configuration output.
A retained optional ClientInformation is accepted before any write; a retained
early Finish receipt remains refused before output can legalize it. No phase,
deadline, action, cipher or socket counter resets.

Both actual encrypted evidence readers now limit a new socket read to the caller's
available destination. This prevents a complete frame from advancing the host
while a coalesced next frame remains hidden in native cutover plaintext. Existing
retained plaintext is still consumed first. The same socket, ciphers, immutable
deadlines and cumulative native counters remain authoritative.

## Validation and limits

Rust 1.99, at most two jobs, incremental disabled, locked/offline:

- formatting passed;
- the original host diagnostic connection target passed 22 scripted tests,
  including two new retained-tail boundary regressions;
- workspace all-target checking passed;
- host all-target Clippy with warnings denied passed;
- native-http playtest-host test targets compiled and linked with `--no-run`
  against the existing OpenSSL 3.5.9 prefix;
- native-http playtest-host all-target Clippy with warnings denied passed.

The host-only scripted tests use no socket, authentication, native provider,
server or external fixture. Native/auth/application/runtime tests were not run.
No container, listener, deployment, admission gate or Railway state changed.
The separate production replacement drivers and every runtime/host/client gate
remain pending their existing owners.
