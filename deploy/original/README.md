# Independent guarded image packaging

This is a prepared source recipe, not a built, tested, published or deployed image.
It builds the guarded `ironleaf-playtest-host` and its fixed Rust PID1 supervisor.
The guarded host admits only while its live nonce-bound supervisor lease and
observed containment limits are present; default and `native-http`-only builds
remain closed. This source change has compile/link evidence only and does not
qualify startup. The recipe has no listener healthcheck,
EXPOSE, automatic restart or service selector. Do not use check-config as health.

Image inputs are the full repository context with the root allowlist `.dockerignore`,
original crates and only their declared scratch dependencies. No historical code,
assets, account fixture, Git directory, tools, credential or legacy world enters
the image. Cargo uses the root lock, `--release`, GNU x86_64, guarded-launch and two
jobs. Both Linux amd64 base manifests were resolved read-only on 2026-10-12:

- Rust 1.99.0 trixie: `sha256:d3ba1ad5d5b5a180ca8428b4fab8543a1b3933b32a8a7ad90a7ebbaf5497203a`.
- Debian trixie-slim: `sha256:918311b7b6c4c6f68b232ba516584925f6c78ad82b6fd534b98979df6438e483`.

Primary catalog: https://raw.githubusercontent.com/docker-library/official-images/master/library/rust
Registry metadata: https://registry-1.docker.io/v2/library/rust/manifests/1.99.0-trixie
and https://registry-1.docker.io/v2/library/debian/manifests/trixie-slim . No
M82 image was built or executed. Separate exact-M81 build-only attempts pulled
these pins, passed native hashes/context copy, and stopped at Cargo registry DNS
failure before compilation; no final image resulted. Digest metadata and partial
build steps establish no application or native runtime qualification. Runtime receives CA trust data from the pinned build image and
copies libgcc_s.so.1 from that same pinned builder; no apt installation or native
OpenSSL stack rebuild occurs. Readelf-only inspection found libcrypto needs GLIBC_2.38
(libssl needs at most GLIBC_2.34), ruling out bookworm glibc 2.36. Trixie libc6
is 2.41: https://packages.debian.org/trixie/libc6 . Metadata compatibility is
not loader execution proof. No OpenSSL CLI/package stack is copied.

## Offline native input

Stage the already supplied OpenSSL 3.5.9 prefix without native execution:

```sh
python3 deploy/original/stage-native.py \
  --prefix /workspace/tooling/openssl-3.5.9 \
  --license /workspace/tooling/native/openssl-3.5.9/LICENSE.txt
```

The generated `native-input` is ignored and never committed. Copying hashes is
not new native qualification. Staging refuses overwrites and source escapes,
allows only headers, four shared-library names and the declared license, and
materializes internal library aliases as regular bytes. Staging inspects ELF64,
x86_64 and GLIBC version metadata with readelf and refuses requirements above
2.41. It normalizes directory/file modes to 0755/0644 for the nonroot reader. Every copied regular
file and the deliberate empty OpenSSL config gets SHA256SUMS. No openssl CLI,
legacy provider, engine, system config, certificate private key or credential is
copied. The default provider is built into libcrypto; unused provider modules
are absent and OPENSSL_MODULES names the packaged empty directory.

Build-time OPENSSL_DIR and IRONLEAF_OPENSSL_359_PREFIX both name the exact image
prefix `/opt/ironleaf/native/openssl-3.5.9`, with vendoring disabled. The image
build checks all declared native hashes and embeds an exact native-library runpath.
Docker directly executes the Rust supervisor; the older shell entrypoint remains
source history and is neither copied nor executed. Because both binaries are
dynamically linked, the qualified outer controller must supply the reviewed empty
loader/proxy environment before exec and verify the final image and executable
hashes. In-process checks are defense in depth after loader execution. The GNU OS
loader remains responsible for normal libc/GNU dependencies. No fallback native
stack is intentionally shipped.

The fixed image entrypoint is `ironleaf-playtest-supervisor`. It requires operator
configuration `IRONLEAF_ALLOWED_UUID`, constructs the bounded host arguments and
supports only explicit fresh or epoch-bound resume mode. Missing, malformed, nil
or wildcard membership values fail in the host parser.
This config grants membership eligibility only after actual sealed service UUID
matching before Finished, never authentication or launch permission.
No invocation of that path is authorized by this recipe. USER 2626 is nonroot. Only
its new parent world directory is prepared; the run root remains absent until a
qualified application owns creation. There is no VOLUME or legacy mount access.
Do not attach, modify, convert or chown the existing Anvil volume.

`railway.toml` is an independent proposed path configuration only. Do not apply
it to the existing service before all gates and rollback/backup checks pass.
Preserve existing deployment `2b4dc527-6e1c-4fdc-8be6-8d936c185939`, legacy source
`e699c53d1b466ac1501791ba724ef8d95f5029c5` and its original volume/config mappings
as rollback inputs; their retention/restore evidence must be rechecked later.

Remaining gates: protected image and outer-controller build and hash review,
permitted exact-pin startup failure/cleanup qualification, successful authenticated same-socket play,
and user client validation. The platform-blocked M77 fixture is not reproduced
by these files and must not be routed around. No successful image build,
application/native/test runtime, live auth, listener exposure, Railway change or
new resource is established by these partial build-only attempts.

## Required offline distribution notices

The recipe now requires ignored `deploy/original/notice-input` before any build.
`stage-notices.py` reads the authoritative root Cargo.lock, each explicitly named
cached source package and its existing `.crate` archive. It verifies archive SHA256
against the lock and exact Cargo.toml identity; it copies every regular
LICENSE/LICENCE/NOTICE/COPYRIGHT/COPYING file, including nested notices, only when
source bytes match that locked archive. It never extracts or copies implementation
code. The source/archive notice sets must agree. Missing/unknown declarations,
license text, changed bytes, escapes and excessive input sizes fail closed. It
covers all 161 registry entries in the lock, conservatively including optional and
other-platform packages; this is not a claim that all enter the Linux binary.

```sh
python3 deploy/original/stage-notices.py --lock Cargo.lock \
  --registry-source /workspace/tooling/cargo/registry/src/index.crates.io-1949cf8c6b5b557f \
  --registry-cache /workspace/tooling/cargo/registry/cache/index.crates.io-1949cf8c6b5b557f \
  --distribution-manifest /OWNER_SUPPLIED/pinned-distribution-notices.json
```

The required explicit distribution manifest has exactly four components:
`rust-stdlib`, `libgcc`, `ca-bundle` from the pinned builder image, and `base-os`
from the pinned runtime image. Each component declares `name`, `version`, HTTPS
`origin`, exact `source_image` digest, `source_root`, and nonempty `files`, each with
relative `path` and exact `sha256`. Only regular allowed notice basenames under
that root are copied. Rust version must be 1.99.0. No guessed distribution paths
or invented standard license texts are accepted. No manifest or notice source
was acquired from executing a container. Declared image origins still require
independent provenance/coverage review; this collector cannot prove legal sufficiency.

Output preserves exact bytes, package/version/source/checksum records, declared
system component origins, a bundle SHA256SUMS, and CARGO_LOCK_SHA256. Docker checks
both bundle hashes and the actual build lock hash, then retains the bundle under
`/usr/share/doc/ironleaf/third-party`. Root LICENSE/THIRD_PARTY_NOTICES.md and the
linked license inventory and source-only `docs/PROVENANCE.md` are retained separately; OpenSSL's
own LICENSE.txt remains in its native prefix. No generated third-party notices
are committed, relabeled as Ironleaf-owned or published.

Four locked archives lack packaged license text: `jni@0.22.4`,
`jni-macros@0.22.4`, `jni-sys-macros@0.4.1`, and
`rustls-platform-verifier-android@0.2.0`. Optional reviewed upstream inputs can
supply those missing notices without altering or substituting the archives:

```sh
python3 deploy/original/stage-notices.py --lock Cargo.lock \
  --registry-source /OWNER_SUPPLIED/registry-source \
  --registry-cache /OWNER_SUPPLIED/registry-cache \
  --distribution-manifest /OWNER_SUPPLIED/pinned-distribution-notices.json \
  --supplemental-manifest /OWNER_SUPPLIED/supplemental/manifest.json \
  --supplemental-root /OWNER_SUPPLIED/supplemental \
  --output deploy/original/notice-input
```

Both supplemental flags must appear together. The schema-1 manifest binds the
exact Cargo.lock SHA256 and contains `packages`, each declaring `name`, `version`,
`archive_sha256`, `repository`, `commit`, `path_in_vcs`, `license_declaration`, and
nonempty `files`. Those identities must match Cargo.lock and the locked archive's
Cargo.toml and clean `.cargo_vcs_info.json`. Archive metadata inspection is bounded
and refuses duplicate identity members. Each file declares `upstream_path`,
`path` (`NAME-VERSION/UPSTREAM_PATH`), exact commit-pinned GitHub `url`, `sha256`,
Git `blob_sha1`, integer `bytes`, and `retrieval` equal to
`authorized GitHub read-only connector`. Only allowed notice basenames in the
package's own VCS directory or its ancestors are accepted. Absolute, traversal,
noncanonical, control-character and backslash paths, symlink components,
duplicates, changed bytes and unused package entries are refused. Supplements
are accepted only for missing license text; they cannot override archived notices.
Existing archive/source notice-set and cumulative file/byte budgets remain.

The source owner must review the actual upstream retrieval receipts, package
applicability and supplied license bytes before treating a complete bundle as
ready for an image. A declared URL/retrieval label and a self-consistent blob hash
do not independently authenticate inclusion in the named Git commit. This script
performs offline identity checks, not retrieval or legal clearance. It records the
supplemental manifest SHA256 and preserves declarations and exact copied bytes
under `supplemental/NAME-VERSION/UPSTREAM_PATH` separately from archive notices.

`r-efi@6.0.0` contains the full MIT grant and copyright notices in root `AUTHORS`.
That file is accepted only for the reviewed lock checksum, archived VCS commit
`7e1b0322d31d625f81a5656096330934f9cd835d`, repository/license declaration and
SHA256 `d027e91dbc9cdbb2f1190068e498bd6b61cff022b6a032b191021ba658d96111`.
The source bytes must still match the locked archive. This is not a generic
AUTHORS allowance; other package/version/hash combinations cannot satisfy the
license-text requirement that way. The entire file is preserved unchanged.

Generated manifests, notices, dependency archives and native inputs remain
private ignored build inputs, never source-committed. GitHub checkout alone
provides neither native-input nor notice-input; the existing build worker must
prepare the complete private context. A complete all-lock notice bundle, its
upstream receipt review and the build result have not been established by these
source/helper checks.

This amendment received only offline source/synthetic helper checks, not a Docker
build or runtime check. The external build reviewer owns container validation;
its reported Cargo DNS failure and lack of a successful image remain blockers.
The recipe is prepared packaging, not a distributable release or clearance opinion.

M85 makes world mode explicit: `IRONLEAF_WORLD_MODE` is `fresh` by default or
`resume` by operator choice. Fresh refuses `IRONLEAF_WORLD_EPOCH` and existing
run data. Resume requires that explicit expected epoch, uses `--resume-world` and
strictly loads the fixed `IRONLEAF-WORLD01` namespace. No epoch discovery authorizes
load, no unknown data is overwritten and no mount is changed. World-only resume
preserves supported saved edits but creates disposable player position/inventory;
nonempty saved actor/identity tables are refused. Unsupported mapping or missing
supported ground spawn retains the loaded owner and fails. Neither mode alone
opens the launch gate. CLI world-save failure exits74 with explicit sync confirmation
status, preserves on-disk artifacts, and reports that process exit can lose unsaved
memory; it is not automatic recovery. The three-second terminal-save reservation
is inside the original whole thirty-second deadline. I/O containment remains
unqualified and this image recipe has not been built/run at M85.
