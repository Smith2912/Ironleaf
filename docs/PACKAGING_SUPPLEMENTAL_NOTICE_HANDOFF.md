# Private packaging source handoff

This authored packaging-only change extends M87 source (a92e4c56) atop the
06c2cf6a disposable-world documentation commit. The user explicitly approved
applying and pushing this fix to the existing private rewrite branch. No other
project publication is authorized. No runtime or admission source changed.

Review corrections: use bounded sequential archive metadata inspection and reject
duplicate identity members; validate manifest shapes, exact safe identities,
paired inputs and regular roots; refuse internal supplemental symlink ancestors;
retain cumulative copy budgets and unused-entry rejection. Recognize r-efi's
actual archived full MIT grant in AUTHORS only with exact package/archive/VCS/
repository/license/file-hash pins. Generic AUTHORS remains excluded.

The earlier transfer ZIP was not successfully materialized; no transferred patch
or manifest hash is claimed verified. The source owner authored this correction
from the relayed contract and independently inspected the existing locked r-efi
archive and AUTHORS. Dependency/native bundles and real supplemental notice bytes
are not part of this commit. Declaration/hash consistency alone is not an
independent upstream commit-tree receipt or distribution/legal clearance.

Validation: 17 original offline synthetic Python packaging regressions passed,
covering exact-byte/output-manifest binding, default behavior, unused overrides,
identity/hash/path/dirty-VCS failures, missing/changed/symlink files, internal
symlink ancestors, duplicate metadata/notices, input pairing and finite budgets.
An additional offline real r-efi-only pipeline checked the root lock's archive
checksum, metadata/VCS pins, and copied AUTHORS (3733 bytes; SHA256
 d027e91dbc9cdbb2f1190068e498bd6b61cff022b6a032b191021ba658d96111).
Its four system component inputs were synthetic. This is not a full 161-package
notice bundle or system-notice provenance result. No Rust source changed; prior
M87 Rust checks are not rerun or reattributed to new runtime evidence.

Build worker contract: see deploy/original/README.md. Keep the existing pinned
native and four distribution-component inputs. Use the authoritative full lock
and both --supplemental-manifest and --supplemental-root, with the four missing
archive-license packages only. Their actual reviewed retrieval receipts and
bytes must match the supplied archive/VCS/package/file declarations. r-efi
needs no supplemental entry and an unused entry for it is refused. Output must
be absent before staging. Preserve all 161 lock entries, exact-byte notices,
CARGO_LOCK_SHA256, inventory.json and SHA256SUMS in ignored notice-input.

The existing image-build workstream owns compile-only container validation. No
image was built, published or run here, no native/runtime test executed, and no
listener, live authentication, Railway mutation or admission-gate relaxation
occurred. Full bundle/receipt review, image build and existing runtime/host/client
qualification blockers remain independent gates.
