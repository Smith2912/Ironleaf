# M58 forward-only private proprietary scope

The owner explicitly chose a private proprietary original Ironleaf product and
confirmed sole project ownership with AI-assisted work and no outside developer,
employer or contractor contribution owner. This transition implements that choice
for owner-controlled original source, tests and project-authored docs. It makes no
copyrightability, chain-of-title, clean-room or legal-clearance guarantee.

## Exact scope and preserved history

The root LICENSE states a short prospective all-rights-reserved policy and refers
to THIRD_PARTY_NOTICES.md. The prior M57 revision
97028622bd123d0b6a1c9fbd9293f743ce168957 and earlier valid GPL grants remain unchanged.
No historical commit, inherited implementation or third-party material is relicensed.
Main6b553ead0b476cd25d76955b0638b362c6035997 and wave04
e699c53d1b466ac1501791ba724ef8d95f5029c5 remain the separate preserved baseline;
no default-branch, visibility, deployment or Railway change is part of this work.

All ten manifests inherit the workspace license-file and keep publish=false.
Cargo resolves each license_file to ../../LICENSE and reports license=null and
publish=[]: the proprietary terms are a file, not an invented SPDX identifier.
No Rust source, dependency or Cargo.lock changed.

The exact previous LICENSE (35823 bytes) and active PR template (328 bytes) are
preserved as docs/governance/GPL-3.0.baseline.txt and
PULL_REQUEST_TEMPLATE.baseline.md. The three existing baseline governance files
remain unchanged. These five named files are expressly excluded historical
material; upstream names, links and notices remain. The archive index is new
original guidance. The active PR template, README, AGENTS, BRANCH_REVIEW and PR
draft are newly authored/current project guidance. PROVENANCE keeps the historical
ledger and adds a dated current-scope record rather than rewriting prior evidence.

Specification-derived finite vectors, third-party expression, source citations,
parent observations and standard-library/toolchain notices remain separately
identified. The original harnesses are distinct from their referenced factual
values. No generated registry/schema, game implementation or archive is imported.
Future general-purpose dependencies need reviewed licenses and retained notices.

## Actual checks and publication boundary

Cargo metadata verified ten local packages, no registry/Git dependencies, correct
root license-file resolution and disabled publication. Cargo package --workspace
--list --allow-dirty --offline --locked succeeded without creating packages;
all ten lists include LICENSE and no historical archive paths. It warned only
about absent optional description/documentation/homepage/repository metadata.
Listing is not a distributable-artifact or runtime legal-compliance guarantee.
The root notice/scope records remain repository documents; any later approved
artifact must bundle all applicable notices before distribution.

Formatting, locked offline all-target check, no-run linking and warnings-denied
Clippy passed with Rust/Cargo1.99 and at most2 compiler jobs. All626 existing
original tests passed in103 nonempty binaries, zero failures/ignored. No new tests
were needed for this metadata/documentation change. Serial execution used a fresh
owned TMPDIR,2GiB virtual-memory/128MiB file/256 open-file limits and180s outer
execution timeout with5s kill grace (format60s/link240s). Test-root cleanup was
empty. Logs: /tmp/ironleaf-{fmt,check,link,clippy,tests}-m58.log; metadata and package
lists: /tmp/ironleaf-metadata-m58.json and /tmp/ironleaf-package-list-m58.log.

Four teams reviewed every changed path and preserved archive bytes. GitHub metadata
confirmed the intended existing repository PRIVATE before editing; privacy and
exact remote refs are rechecked before the normal fast-forward push. No public
release, registry publication or source/artifact visibility change is authorized.
This transition establishes neither past exposure/recipient history nor ownership
assignments. Existing applicable permissions remain; no native/reference/account,
software-install or server execution occurred in this source task.
