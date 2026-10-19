# Controlled-yard block projection correction

The ca7 client report said that placing cobblestone also changed the lower
block to cobblestone. Original source inspection found a specific inconsistency:
the native controlled yard projected its internal material as stone state1 in
initial and resumed chunks, but as cobblestone state14 in placement corrections.
Placement sends the clicked support's authoritative state before the adjacent
target update. That support correction could therefore visibly recolor a cell
whose authoritative model state had not changed. This is a source-derived
explanation, not a replay or packet capture of the human's client session.

The dedicated yard already declares a single cobblestone material. Its bootstrap
now supplies the same explicit wire fill14 used by gameplay corrections. The
legacy chunk renderer and section codec retain air0/stone1 behavior; the new
explicit profile admits only stone1 or cobblestone14, with air0 and zero fluids.
Heightmaps use solid occupancy rather than the literal state1, so the original
yard heights survive this mapping choice. Neighbor chunks remain empty.

This repairs projection, including a resumed placed cell. The authoritative
placement guard, face offsets, one-cell command, one-item debit, source slot,
resource ledger, motion, menu revision, output staging and save format are
unchanged. A saved BlockState9 remains the same owned material. No migration,
refill, reset, additional material, registry dataset or authentication change is
introduced. Generic and hand-only stone profiles retain their existing mapping.

Original regressions decode the actual native initial and rebuilt chunk packets
and placement block updates for main hand and offhand under both Legacy8 and
Material64. They compare the complete model snapshot for exactly one changed
target, retain the support, debit the chosen stack once, preserve other slots,
cursor, wear and budget, reject a stale repeat, and roundtrip the actual v3 codec.
The resume fixtures use synthetic confirmed epoch1, not an actual disk save.
Separate section vectors pin cobblestone14 bytes and strict legacy refusal;
chunk vectors retain generic stone and heights across negative and positive
section boundaries. Existing output-preparation and scripted transport failure
tests remain necessary transaction evidence. Actual test outcomes are recorded
in the component validation receipt, not inferred from these test descriptions.

This is original implementation and synthetic offline evidence using the
previously retained finite state14 fact. No new foreign source, registry data,
reference software or real client is used. The historical ca7 and qualified3b
release are preserved; this separate branch is not deployment or client proof.
Real-client placement and reconnect acceptance remain unproved until retested.
