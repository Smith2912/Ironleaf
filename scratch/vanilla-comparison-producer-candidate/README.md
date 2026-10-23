# One-origin current-generator diagnostic

This dormant standalone original program calls the existing Ironleaf
`generation::generate_chunk`, `snapshot::encode_snapshot` and
`admitted_snapshot_export::render_snapshot_view`. It adds no terrain algorithm,
dependency download, world/library rewrite, native route, reference input or
workspace member. Crate publication is disabled.

Inputs are fixed: seed0, chunk(0,0), block Y[-64,320). The caller explicitly
assigns internal state0 to propertyless air and state1 to propertyless stone for
this experiment. This is not a native registry-ID mapping. The actual generator
is `ironleaf:random-columns-v1`; normal Overworld settings, biomes, heightmaps,
features, structures and ancillary generation metadata are unsupported.

After ROOT allocates the existing shared target/offline single-job check, the
program takes one already-owned absolute output directory and exclusively creates:

- `candidate-seed0-origin.ilcs`
- `candidate-seed0-origin.view.json`
- `candidate-seed0-origin.receipt.json`

The receipt is written last. On an I/O error, partial new files remain and must
not be accepted as a complete result. Existing files are never overwritten. The
worker must bind source/binary/input/output hashes, actual command/result and
source bookends externally; no hash dependency is added here.

Generation is capped at256 column samples,4096 RNG draws and98304 entries. ILCS
is capped at983064 bytes; the shared numeric view at16MiB; the receipt at4096
bytes. A sparse default applies only within the declared vertical interval.

The first genuine comparison should use an actual vanilla26.3 seed0 normal
Overworld observation at the same coordinates and explicitly qualified sample
domain. Count available block mismatches and all unavailable/unsupported samples
while retaining the different actual generator identity and saved-state timing.
Do not relabel these custom columns as a vanilla noise generator to pass the
existing strict partial adapter. Keep that adapter and its tests unchanged.

This program does not run Minecraft, read a JAR or save, authenticate a capture,
fill missing biomes/metadata, create a zero-tick fixture or prove parity. Compiler,
formatter and executable checks require the owner's exact source/command/lease
allocation. None is claimed by this source preparation.
