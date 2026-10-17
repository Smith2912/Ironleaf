# M77 replacement-driver source handover

- Base commit: `1427b04040af77c35c10e3c016ed60e4127bc0c7`
- Source-only patch SHA-256: `8359c645179bb7bfb071ada54a1eee5a5b23b9eea61231aa10193d8aece769bd`
- Patch hash recipe: `git diff --cached --binary -- <the five paths below> | sha256sum`
- Runtime executed: `false`
- Runtime qualified: `false`

The patch consists of exactly these five source files:

| Path | SHA-256 |
| --- | --- |
| `crates/ironleaf-host/src/keepalive.rs` | `8c8d10d486b918494e6abae93843b3cba26dd0f7f3a694d46058d8d2fd5adc1b` |
| `crates/ironleaf-host/src/diagnostic_connection.rs` | `81d56d44564580c589437039ae88c3e171e3689fec65dc32a80c491e8aa2c200` |
| `crates/ironleaf-playtest-host/src/session_pipeline.rs` | `9423cb68ee46df205472f8fa52c6ae3efe81d0c95de45edc4eff5b5e68437ccb` |
| `crates/ironleaf-playtest-host/src/world_session.rs` | `7ebe9fb058892121de7e262877db93555670b6a894040493fe8fb11481eaf28c` |
| `fixture/src/production_replacement_drivers.rs` | `5f09d2b796cc1dc44f36657b0116a1c98e075df6d6867eda0bc97d73611954c2` |

The source adds readonly configuration/play/keepalive/output observations, exact
same-nonce and monotonic duplex-usage assertions, a post-login pending-write
baseline, final-shutdown usage witnessing, exact early-input refusal, and a world
handoff bound to the production terminal-checkpoint API.

Locked offline Clippy with warnings denied and locked offline test compilation
with `--no-run` passed in the isolated candidate. No test, fixture, executable,
native/auth flow, server or runtime was executed.

Integration owner note: unpublished M88 commit
`788f56909439a7ce0d6931ea10a8c646600af379` was not available, fetched,
reconstructed or modified here. Apply or cherry-pick this handover onto that
owner's M88 work, resolve overlaps there, and repeat locked offline compile-only
checks. The retained-input classification and early-Finish behavior supplied by
M88 remain authoritative. Runtime orchestration and qualification remain a
separate gate.
