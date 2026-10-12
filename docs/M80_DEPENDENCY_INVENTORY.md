# M80 static dependency inventory

Audited source commit: `f393c8da2acc911a60a10fca42ed6bec559cff6c`.
Verified tree: `51900a6031fc47d794082d05e6fec3868e41142b`.
The inventory covers the lockfiles in that immutable source revision. This
documentation/tooling patch does not change any Cargo manifest or lockfile.

[`m80-lockfiles.json`](../tools/dependency-inventory/m80-lockfiles.json) records
every package name, exact locked version, source, checksum and dependency string,
along with each input lockfile's SHA256. Local packages have no registry checksum
or source in Cargo's lock format; their fields remain null. License fields are
explicitly unknown because package license metadata was not verified. A checksum
is an identity record, not a license grant or proof of legal clearance.

## Graph boundaries

The root `Cargo.toml:1-9` selects ten internal crates and disables publication.
All member manifests inherit the root license-file and publication policy. Root
dependencies are internal relative paths; `Cargo.lock:5-84` contains ten local
packages, with zero registry, Git or Pumpkin-named packages. The root does not
depend on scratch candidates. Host's NBT and status-host's wire direct edges are
dev dependencies; the lockfile does not distinguish those edges from normal ones.

Each scratch candidate has its own `[workspace]` and `publish=false`. These are
separate selectable build inputs, not root members or historical governance.
Optional native/HTTP entries may remain in locks even when features are disabled.
Lock membership is not evidence that a package is built under selected features.

| Lockfile location | Total | Local | Registry | Git | Pumpkin named |
| --- | ---: | ---: | ---: | ---: | ---: |
| Root | 10 | 10 | 0 | 0 | 0 |
| scratch/attempt-budget-candidate | 3 | 1 | 2 | 0 | 0 |
| scratch/attempt-worker-candidate | 1 | 1 | 0 | 0 | 0 |
| scratch/auth-admission-candidate | 177 | 16 | 161 | 0 | 0 |
| scratch/auth-json-candidate | 1 | 1 | 0 | 0 | 0 |
| scratch/cipher-cutover-candidate | 170 | 9 | 161 | 0 | 0 |
| scratch/http-candidate | 163 | 2 | 161 | 0 | 0 |
| scratch/native-offline-candidate | 1 | 1 | 0 | 0 | 0 |
| scratch/session-service-candidate | 165 | 4 | 161 | 0 | 0 |

The four large scratch locks have identical sets of 161 registry identities
including versions, sources and checksums. They include OpenSSL 0.10.81,
openssl-sys 0.9.117, reqwest 0.13.5, rustls 0.23.45, Tokio 1.53.2,
aws-lc-rs 1.18.1, aws-lc-sys 0.45.0 and ring 0.17.14. The separate budget lock
contains Tokio 1.53.2 and pin-project-lite 0.2.17. All registry sources are
`registry+https://github.com/rust-lang/crates.io-index`.

`scratch/http-candidate/Cargo.toml:8-12` declares OpenSSL, reqwest with rustls/query
and default features disabled, and rustls with defaults disabled. Rustls's manifest
range is `>=0.23.45, <0.24`; the lock selects 0.23.45. Its README:48-59 confirms
OpenSSL remains in the graph despite no OpenSSL calls in that library.

Native inputs are outside the lock inventory. The opt-in native candidate's
`build.rs:4-31` requires Linux x86_64 GNU, an absolute
`IRONLEAF_OPENSSL_359_PREFIX`, a 3.5.9 header marker and `lib/libcrypto.so`, then
emits a dynamic crypto link. Line 22 explicitly says the marker is not package
provenance. This inventory does not cover linked library bytes, providers,
loader inputs, operating system or toolchain distributions.

## Notices and deployment inputs

Preserve `LICENSE`, `THIRD_PARTY_NOTICES.md`, and `docs/PROVENANCE.md`.
`THIRD_PARTY_NOTICES.md:12-26` excludes five historical governance/license files
from the prospective proprietary notice and active build/runtime inputs. Their
Pumpkin names and links preserve upstream attribution. `docs/PROVENANCE.md:67-86`
records prior Pumpkin exposure; it does not assert a legal clean room.
The older license ledger at lines 106-111 is historical under lines 12-14.
No Pumpkin reference was found in current crate/scratch source or manifests.
Neither that search nor package-name matching proves independent authorship.

The M80 tracked tree contains no Railway, Docker, Nixpacks, Railpack, Procfile,
`.cargo` configuration or CI deployment workflow. README:48-50 preserves the
separate legacy Railway deployment. No external service configuration was queried,
so the deployed revision, build/start commands and image inputs remain unknown.
Cargo exclusion alone does not exclude historical archives from a whole-tree
container copy. Keep those archives outside product packaging as required by
`THIRD_PARTY_NOTICES.md:65-67`, while preserving applicable distribution notices.

Before integrating scratch dependencies into a product graph, the implementation
owner should attach verified package license metadata and required notice artifacts
for the selected graph, plus a separate native/OS/toolchain inventory. The existing
third-party notice references prior HTTP review but does not enumerate all 161
packages' license obligations. This report provides no legal-clearance claim.

## Reproduction and validation

Use Python 3.11 or later with its standard library only:

```sh
python3 tools/dependency-inventory/inventory.py
python3 tools/dependency-inventory/inventory.py --check tools/dependency-inventory/m80-lockfiles.json
python3 -m unittest discover -s tools/dependency-inventory -p test_inventory.py -v
```

The default root is inferred from the script location; `--root` can select an
exported source tree. Selection is exactly `Cargo.lock` and `scratch/*/Cargo.lock`.
JSON order is stable, with relative paths and no timestamps or machine paths.
Each input is capped at 8 MiB and 10,000 packages. Symlink inputs/directories,
duplicate identities, unknown source kinds, malformed dependencies and missing
or invalid registry checksums are rejected. The script never invokes Cargo,
package build scripts, dependency programs or network operations.

Nine synthetic tests passed using owned temporary directories. They cover exact
identities/scopes, deterministic output, checksum validation, duplicate rejection,
license uncertainty, size/format/dependency bounds, symlink rejection and exact
inventory comparison. Regeneration matched the committed JSON byte for byte.
These are tooling tests only: no gameplay/runtime qualification, live
authentication, listening sockets, Railway changes or game tests occurred. The
stopped M77 qualification task was not resumed. M80 test counts and dependency
independence do not establish a playable server.
