# Java numeric primitives and original column generation

M16 adds pure bounded arithmetic/randomness and a separately original random-column
terrain rule. No vanilla noise graph, height/biome/registry data, Minecraft seed
derivation, structures, ores or world compatibility is claimed. Inputs are explicit
caller seed, chunk position, y range, default/fill states and resource limits.
There is no I/O, disk mutation, implicit load, crypto or Java runtime dependency.

## Primary specification and independently authored numeric scope

The [Java SE25 Random specification](https://docs.oracle.com/en/java/javase/25/docs/api/java.base/java/util/Random.html)
specifies the48-bit seeded linear-congruential stream, bounded integer selection and
two-draw long construction. JavaRandom48 independently expresses those numeric rules:
new(i64) transforms to48-bit state; next_bits returns requested high bits after one
state update; next_int returns RandomDraw { value, draws }; next_long combines two
signed32-bit words, sign-extending the low word before wrapping addition rather
than simply concatenating unsigned halves. next_int's non-power-of-two acceptance
uses the equivalent positive cutoff floor(2^31/bound)*bound to exclude the incomplete
last residue group; power-of-two selection uses scaled31-bit output. No Gaussian,
floating output, subclasses, newer PRNG families or full java.util.Random API is added.
Valid next_bits counts1..=32 and positive integer bounds are explicit. A per-call
maximum_draws and staged state make all next_int failures preserve the original
state; this resource error/transaction policy is original, not a Java exception rule.

The [Java SE25 Math floorDiv/floorMod contract](https://docs.oracle.com/en/java/javase/25/docs/api/java.base/java/lang/Math.html#floorDiv(int,int))
defines floor quotient/remainder, distinct from truncation for negative quotients.
floor_div/floor_mod preserve its i32 MIN/-1 wrap behavior, return a typed zero-divisor
error and use explicit wrapping product/subtraction for the remainder relation.
The [Java SE25 numeric language specification](https://docs.oracle.com/javase/specs/jls/se25/html/jls-4.html#jls-4.2.2)
provides integer width/overflow context; the implemented surface is deliberately
integer-only, with explicit Rust wrapping/casts rather than implicit numeric parity.

These primary pages were retrieved2026-10-11, including Random's illustrative
algorithm snippets. That public specification exposure is acknowledged; no linked
JDK/game implementation or external fixture dataset was inspected/copied/imported.
Rust source was independently authored from the numerical requirements. Citation
does not grant arbitrary implementation/data reuse or establish game algorithm use.
No Java oracle, helper program, test or game runtime was executed.

## Original generation API and seed policy

generate_chunk(GenerationSpec, GenerationLimits)->Result<GenerationOutput, GenerationError>
returns a complete staged ChunkSnapshot plus samples and actual draws. GenerationSpec
contains position, seed:i64, minimum_y and exclusive maximum_y:i32, default_state and
fill_state. Every local x/z in0..15 corresponds to its global signed block column.
The16x16 partition is the branch's original policy. Both global endpoints for each
axis are checked representable in i32 before sampling; unrepresentable chunk
coordinates return CoordinateOverflow. Vertical span must be0..=i32::MAX-1 so
span+1 is a positive bounded-i32 random bound; inverted/wider spans return InvalidRange.
No release height or dimension is inferred.

For each global (x,z), reinterpret seed and sign-extended coordinates as u64 bit
patterns. The original noncryptographic mix is:

`mixed = rotl17(seed_bits + 31*x_bits) XOR rotl29(131*z_bits)`

`column_seed = rotl11(mixed * 2654435761)`

All additions/products wrap modulo2^64. Rotations are64-bit; the result is interpreted
as i64 then passed through JavaRandom48's seed transform. This mix is newly selected
internal policy, not a specified Java/game seed mix or statistical-quality claim.
No generic noise implementation or data table is involved.

One independent bounded next_int(span+1) selects height0..span for each column. Filled
cells are minimum_y through minimum_y+height exclusive; all other cells remain the
configured default through snapshot absence. The same global column/seed/range gives
the same height regardless of chunk generation order, because no chunk-local shared
PRNG call history enters it. This is coordinate determinism, not continuous smooth
terrain or a proof of vanilla seam behavior. Adjacent columns may have abrupt steps.

## Bounds, staging and snapshot semantics

GenerationLimits independently caps samples, PRNG draws and non-default entries.
At least256 samples and draws are required before generation begins; successful
output reports exactly256 samples. Actual rejected/accepted PRNG draws share one
remaining budget across all columns, rather than resetting it per column. A single
bounded numeric call stages its local PRNG; no caller-owned random/store state exists
to mutate. Every error returns no GenerationOutput.

All heights are staged in a fixed256-element u32 array. With distinct fill/default
states, actual entry count uses checked addition and is compared to maximum_entries
before heap allocation. On successful preflight only the exact count is fallibly
reserved (AllocationCapacity on failure); entries are emitted then sorted in-place
without an owned map or second snapshot. Output is strictly ordered LocalBlockPos
(x,y,z), unique and non-default, suitable for existing restore/editor validation.
Height/range checks ensure emitted y remains in i32, even at signed endpoint extremes.
Snapshot allocation is private until complete, never partially installed into a world.

Equal fill/default is allowed: sampling/draw budgets still apply, but no redundant
default entries are emitted. A zero span still uses bound1 per column, consuming
256 draws and producing zero entries. SampleLimit, DrawLimit and EntryLimit remain
distinct. Error precedence is range, global coordinate, sample budget, minimum draw
budget, then staged per-column draw/count checks and allocation. Large requested
budgets do not imply reserving their configured maximum; allocation uses actual count.
These are per-call logical work/entry bounds, not exact allocator byte or global CPU
quotas. Fixed descriptor storage, caller repetition and selected huge accepted ranges
retain normal platform/resource limitations. No chunks are silently clipped.

## Integration and evidence

Lead owns module wiring and the separate generated-snapshot-to-ChunkEditor adapter,
editing/motion fixture integration and compile validation. World team owns these
numeric/generation sources/docs; simulation owns independent numerical and original
terrain fixtures; protocol performs independent read-only review. Tests are authored
source only and may be compiled by lead, never executed. No game archive/assets/data,
Pumpkin source, denied implementation, install, deployment or runtime was accessed
by this team. Numeric specification scope and original terrain policy must remain
separate in every support claim. Remaining release-specific world-generation inputs
are still in WORLDGEN_REQUIREMENTS.md. New authored work is GPL-3.0-only; broader
prior exposure remains in PROVENANCE.md without a legal clean-room claim.

Independent source review found no required correction in the ten simulation-owned
numeric/generation fixture bodies or the two lead-owned editor/motion fixtures.
The original seed-zero origin arithmetic is explicit: first state205749139540596,
whose division by131072 gives1569741360 with remainder2676; scaled selection gives
height1 for bound2 and height2 for bound4. Fixtures cover staged rejection, signed
floor extremes, canonical entries, coordinate/y endpoints and independent budgets.
The editor adapter applies the tighter editor entry cap before snapshot allocation,
then creates a dirty revision-zero editor with no persisted generation. Entry emission
and sorting work are bounded by accepted entry count; allocator behavior of a later
editor/store is outside the generator's fallible Vec reservation contract. This is
source evidence only, not execution, release parity or a CPU-time guarantee.

The existing long-construction fixture additionally checks a negative second word:
manual base65536 multiplication gives second state234029835660143 and signed low
word-723955400. Its result differs from unsigned concatenation by exactly2^32.
Independent source review of that added edge found no required correction; the
fixture count remains ten numerical/generation bodies.
