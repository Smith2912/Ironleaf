# Source provenance

Ironleaf's initial commit is an audited snapshot of the accepted complete source
baseline, not an independent rewrite and not a claim of vanilla parity.

Upstream: [Pumpkin-MC/Pumpkin](https://github.com/Pumpkin-MC/Pumpkin), commit
[`1859221e7ad1227f43277f74507f921c0acec83f`](https://github.com/Pumpkin-MC/Pumpkin/commit/1859221e7ad1227f43277f74507f921c0acec83f).
The supplied local upstream checkout was shallow and contained one commit.
The import uses a new snapshot history rather than fabricating missing parents
or uploading unaudited historical content. Original upstream author history
remains available at the linked upstream repository.

The accepted corresponding source had 13,507 files, all verified against its
sealed SHA256 inventory before copying. Inventory SHA256:
`02cc9eb62efbbf1330b8fef986657a1bc83637ba77d1df1c87bcb05ff18ce595`.
The source totaled 166,466,752 bytes. Compared with the pinned upstream tree
(13,505 files), six existing files changed, two were added, and none were removed:

- `crates/pumpkin-config/src/networking/bedrock.rs`
- `crates/pumpkin-core/src/net/bedrock/nethernet.rs`
- `crates/pumpkin-core/src/net/bedrock/nethernet/endpoint.rs`
- `crates/pumpkin-core/src/net/bedrock/status.rs`
- `crates/pumpkin-inventory/src/player/player_inventory.rs`
- `crates/pumpkin-world/src/data/player_data.rs`
- Added: `crates/pumpkin-core/src/net/bedrock/nethernet/discovery_gate.rs`
- Added: `crates/pumpkin-core/src/net/bedrock/status/bind_address.rs`

These are the accepted binding, inventory/save, and discovery-gate changes in
the specified baseline. This import adds no further gameplay code. Other pending
patches and experiments were not copied or merged.

Import-only changes: an Ironleaf README replaces the root presentation, the
original README is preserved as `README.pumpkin.md`, and roadmap, provenance,
and branch/review guidance are added. All eight inherited workflow definitions
are preserved byte-for-byte under `.github/workflows/` with `.disabled` appended
to their names. They are reference documents, not active GitHub workflows.
The inherited `.github/dependabot.yml` is likewise preserved with `.disabled`
appended. Its initial upload automatically started three GitHub dependency-update
metadata jobs; cancellation was requested before archiving the configuration.
No generated dependency change was merged. This archive prevents future
scheduled dependency updates without changing repository security settings.
Existing license texts, copyright notices, assets attribution, and crate license
declarations are preserved. The root GPLv3 license does not supersede third-party
asset terms or permissively licensed plugin components.

The source audit found no forbidden runtime/build/reference paths and no matches
for the checked private-key, GitHub-token, AWS-access-key, or private-machine-path
patterns. This is a scoped content audit, not a complete security assessment.
Upstream NBT assets and committed `.chunk` test fixtures are retained; they are
not local runtime saves or player records. Operational evidence and audit scripts
remain outside the repository. No repository build, server/client launch, or new
vanilla comparison was performed for this import. The inherited build workflows
never became active.
