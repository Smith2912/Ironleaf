# Integrated Ironleaf branding

The actual owner-provided Ironleaf artwork is now present and wired into the
Railway playtest status response. The earlier attachment-transfer error is resolved.
No replacement artwork or AI regeneration was used. This is local implementation
and offline verification evidence; no deployment or real game-client display was
performed for this change.

## Authoritative source and deterministic conversion

The supplied file was recovered at `../logo-source/attached-logo.png` and copied
byte-for-byte into the repository. Its complete square composition contains the
green voxel leaf, silver veins/base, and IRONLEAF text.

| Asset under `crates/ironleaf-playtest-host/assets/` | Bytes | SHA-256 |
| --- | ---: | --- |
| `ironleaf-logo-original.png` | 951749 | `fd942396a5fb75a9fdc9a3a1562b4fa511b23e265d9860a319724097bf2e41ae` |
| `ironleaf-status-icon.png` | 6340 | `dfc67bc0701a742554e7201cc4331bb28108b7b829206eaa882671073696109e` |
| `ironleaf-status-icon.base64` | 8478 | `3e49ef6052462b458c4976e66ca18f6c64614b99d60bf6aab30e738b7fbc5979` |

The original is a 1254x1254 RGBA PNG. Installed Pillow 12.3.0 converted the entire
image to RGBA, resized directly to 64x64 with `Image.Resampling.LANCZOS`, and saved
a PNG with `optimize=False, compress_level=9`. No crop, recolor, text removal, or
new design was introduced. The `.base64` file is the literal ASCII prefix
`data:image/png;base64,` followed by canonical base64 of the exact PNG bytes,
without a trailing newline. Keep the original source as the reproducible master;
PNG encoder versions can affect encoded bytes. At 64x64 the complete text is
necessarily small. Both original and derived artwork were visually inspected.

## Actual response and compiled artifact

`crates/ironleaf-playtest-host/src/railway_status.rs` embeds the data URI through
`include_str!("../assets/ironleaf-status-icon.base64")`. This module belongs to
the actual `railway-playtest` binary graph. On a successfully validated status
request it calls the explicit bounded favicon status encoder, frames that payload,
and returns the JSON field `"favicon":"data:image/png;base64,..."`. Login
classification, protocol policy, player counts, and the exact pong remain as before.

`crates/ironleaf-java/src/status.rs` adds an explicit favicon encoder. It escapes
and counts the field using the existing two-pass bounded JSON builder before
allocation. Existing callers keep their previous icon-free output and API.
The caller supplies the trusted, independently checked PNG data URI.

The status classifier retains its 1024-byte frame body, 768-byte original status
JSON cap, and 1027-byte input storage. Only the branded response has a separate
9216-byte JSON cap and 9220-byte frame-body cap, hence at most 9223 encoded frame
bytes including the allowed three-byte frame-length prefix. Actual output uses
less than those caps. The 500 production polls, five-second status deadline,
authentication, player admission and other security quotas were not increased.

The exact three assets are individually allowlisted in `.dockerignore`.
`deploy/railway-original/Dockerfile` copies `crates/` before compiling the
Railway binary. The runtime needs no working-directory image file: the URI is
embedded at compilation. An offline inspection checked all exact allowlist
entries and the Docker COPY/build graph against the asset files and hashes.
Docker is unavailable on this machine, so a container build/context export was
not executed and is not claimed.

## Verification

Installed offline tools only, stable Rust, one compiler job, and dedicated
`target/branding-check` output were used.

- `cargo test --offline --locked -p ironleaf-java --tests` passed, including all
  existing status/session/stream tests and the new optional favicon test. The
  new test checks escaping, exact byte/UTF-16 boundaries, one-byte-under refusal,
  and absence of an icon in the existing plain encoder.
- The actual `railway_status.rs` module was compiled independently with
  `rustc --test` and the freshly built Java/wire libraries; its three tests
  passed. Fragmented and coalesced input plus partial/stalled output return a
  status frame whose favicon decodes byte-for-byte to the repository PNG; PNG
  signature, IHDR and both 64-pixel dimensions are checked. The following pong
  remains exact. Malformed status payload and login refusal tests also pass.
- Pillow verified the PNG and exact pixel equality with a fresh full-art resize.
  Strict base64 decoding reproduces the stored PNG exactly. The preserved
  original hash matches the supplied attachment hash.

The initial normal playtest-host test build encountered concurrent gameplay API
edits outside the branding paths; the independent module test above validates
this exact status source without those unrelated modules. Full integrated host
validation is recorded by the integrating lead after the gameplay edits settle.

The separate opt-in `ironleaf-status-host` is an experimental status-only tool
with no gameplay/authentication and retains its existing icon-free response.
The development host has no server-list status response path. Neither is the
Railway deployment entry point. Branding those tools would require additional
shared session/stream/connection API work outside this bounded change.
