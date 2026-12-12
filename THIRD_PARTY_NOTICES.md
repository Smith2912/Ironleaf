# License scope and retained notices

The root [LICENSE](LICENSE), [LICENSE-MIT](LICENSE-MIT), and [LICENSE-APACHE](LICENSE-APACHE) files cover owner-controlled original Ironleaf source, test harnesses, and project-authored documentation prospectively under the **MIT OR Apache-2.0** dual license. Earlier proprietary notices and historical GPL grants remain unchanged for their respective historical revisions. No legal-clearance or copyrightability determination is claimed over excluded or third-party material.

## Excluded historical material

These exact archived files are excluded from the proprietary notice and are not
active product guidance or runtime/build inputs:

- `docs/governance/AGENTS.baseline.md`
- `docs/governance/BRANCH_REVIEW.baseline.md`
- `docs/governance/CONTRIBUTING.baseline.md`
- `docs/governance/PULL_REQUEST_TEMPLATE.baseline.md`
- `docs/governance/GPL-3.0.baseline.txt`

The first four preserve reviewed baseline governance/template text and its
upstream names and links verbatim; their original notices and applicable terms
remain. The last preserves the exact previous GPLv3 license document, including
its Free Software Foundation notice. No archived material is relabeled proprietary.
Git history and the separate legacy branches retain their original licensing.
The archive index itself is newly authored project documentation.

## Specifications, vectors and observations

Historical wiki.vg/#mcdevs specifications informed wire/NBT concepts. The six
published scalar VarInt examples in `crates/ironleaf-wire/tests/wire_contract.rs`
(`signed_varint_known_bytes`) retain their #mcdevs/wiki.vg attribution. They are
finite specification vectors, not imported implementation. The original test
harness is distinct from those referenced values; this notice makes no ownership
or relicensing claim over third-party expression.

Oracle Java API/JLS descriptions informed independently authored numeric and text
contracts; viewed illustrative snippets were not copied into the implementation.
Finite parent-relayed protocol fields and nonsecret observations retain their
source/provenance limitations. No game implementation, full generated schema,
registry dataset, JAR or extracted asset is a product input. Preserve citations,
rights uncertainties and exposure records in [PROVENANCE](docs/PROVENANCE.md) and
the linked evidence ledgers. A citation does not grant reuse rights.

## General-purpose dependencies

The default production workspace contains eleven original internal crates. The
optional normal `ironleaf-playtest-host/native-http` build now also links the
original admission/cipher/HTTP candidate path libraries and their pinned
general-purpose dependencies. Root Cargo.lock is authoritative for that build;
[M81_LOCKED_DEPENDENCY_LICENSES](docs/M81_LOCKED_DEPENDENCY_LICENSES.md) records
exact package versions and cached license declarations, including explicitly
unknown declarations where source is unavailable. The protected package's
[locked notice seal](third_party/locked-notices/NOTICE_INDEX.json) now preserves
the actual named license/notice texts for all 161 registry packages in that exact
lock, bound to verified crate archives or four exact upstream VCS commits. This
inventory and preservation are not legal clearance.
Rust standard-library/toolchain notices and applicable MIT/Apache-2.0 terms remain
with their distributions. This is not a claim that the toolchain, operating system
or future cryptographic libraries are project-owned or contain no third-party code.
Before adding a library or imported material, record its exact version, origin,
license, required notices and compatibility with the proprietary product. Preserve
those notices separately; the root notice never overrides them.

Scratch packages retain isolated workspaces, but declared optional path libraries
are now part of the launcher's production feature graph. The original
native candidate declares the pinned OpenSSL3.5.9 public ABI, with references in
its ABI inventory; no OpenSSL headers, implementation, library or provider module
is vendored. A qualified receiver's linked OpenSSL distribution retains its own
[Apache-2.0 license](https://github.com/openssl/openssl/blob/openssl-3.5.9/LICENSE.txt)
and distribution notices. The candidate's std-only Cargo lock does not inventory
native loader inputs or grant ownership of them. The independent image recipe
stages the supplied OpenSSL 3.5.9 libraries, headers and its license separately;
those generated third-party inputs remain excluded from the root proprietary
notice and Git. Image distribution and license/notice completion remain gated.

Historical archives and reference artifacts must stay outside product deployment
or distributable packages. Current crates have `publish = false`; do not enable
registry publication or public source/artifact release without explicit authority.
