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

## Runtime documentation permission correction

The existing build worker completed a compile-only image at 7366e413 and its
inventory comparison closed the context gap on worker evidence. Exported-image
metadata then showed the four direct runtime documentation copies were root-owned
0600 and unreadable by USER 2626:2626. Their parent directories were 0755; staged
third-party/OpenSSL documentation was already 0644. No image was started.

The two direct runtime documentation COPY instructions now specify --chmod=0644,
independent of checkout umask. No executable, native, ownership, loader, admission
or runtime setting changed. Two static source-contract tests cover all four
runtime paths and detect the previous mode inheritance. All 19 packaging tests
passed; this is source validation, not rebuilt-image permission evidence.

Existing worker: update to this correction's exact commit, recreate the temporary
compact recipe from the new checked-in Dockerfile while preserving its reviewed
build-stage-only delta, and record its new hash. Reuse the verified native/vendor/
notice inputs with the unchanged authoritative lock, recheck context inventory,
and perform the same compile-only build. Export without starting the image and
verify these four files are 0644 with traversable parent directories for 2626:2626;
retain the 148 native and 420 notice checks and report the new image/OCI digests.
Prior image/recipe IDs belong only to 7366e413 and are not fix verification.

### Follow-up: restore destination directory traversal

The worker's compile-only rebuild at 3c40a722 preserved 0644 document files but
also set their two destination directories to root-owned 0644, preventing USER
2626 from traversing them. The source-only file-mode check missed that COPY
side effect. The reported image 675b66ff82a145a011d7f6830f4ffa5be2b7dfd8e16bf7b715484403ad03938f
was not executed and does not verify the final permission fix.

A single nonrecursive RUN chmod 0755 now restores exactly /usr/share/doc/ironleaf
and /usr/share/doc/ironleaf/docs after every runtime COPY and before USER. The four
file COPY modes remain 0644. Regression checks now model destination-directory
mode changes and instruction ordering, refusing a missing, early or post-USER
correction. All 21 offline packaging checks passed. Executable/native/security
settings and admission remain unchanged; exported-image verification is pending.

Existing worker must rebuild its compact recipe from this correction's exact
commit, record new recipe/context/image/OCI identities, retain native/notice hash
checks, and inspect the export without image startup. Verify both directories
are 0755, four intended files 0644, every documentation path has traversable
ancestors, and all documentation remains readable by 2626:2626. Do not treat
source checks or prior image digests as rebuilt-image permission evidence.
