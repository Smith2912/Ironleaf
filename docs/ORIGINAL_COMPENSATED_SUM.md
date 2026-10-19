# Original bounded ordered compensated sum

`CompensatedSum::from_values(&[f64])` builds immutable diagnostic metadata from
an explicitly supplied sequence. It is a scalar numeric ingredient, not a Java
stream implementation, vanilla target-amplitude reduction or default generator.
The original capacity is 32 visited values, including either signed zero.

## Finite input and operation order

The factory refuses capacity before inspecting inputs. It then visits original
indices in the caller's order and refuses the first nonfinite input at that
index before performing its update. These finite-input and capacity policies are
original bounds, not universal Java domain or exception behavior.

Three local running values start at literal positive zero: a primary total, a
subtractive correction and a separate simple total. Each admitted value first
has the old correction subtracted. The adjusted value is added to the old
primary. Two separate, left-associated subtractions form the next correction:
the new primary minus the old primary, then minus the adjusted value. Correction
is assigned before primary, and the original incoming value is then added to
the separate simple total. No input is sorted, filtered, replaced by its
absolute value or skipped because it is zero. There is no fused arithmetic,
reassociation, float narrowing, clamping or compensated-reduction substitution
inside an existing sampler or deviation estimator.

Finalization first subtracts correction from primary. Only if that candidate is
NaN and the simple total is either infinity does it select the simple total;
otherwise it selects the candidate. Arithmetic on finite inputs can overflow.
The completed object retains those IEEE infinities/NaNs in its diagnostics and
result instead of refusing or canonicalizing them. No NaN payload or sign
equality is promised. A future finite-target caller must retain its own finite
admission; this component does not silently improve or repair overflow.

`count`, `primary`, `correction`, `simple_sum` and `value` return copied metadata.
All fields are private. Construction stages only local scalar state, allocates
no heap, invokes no callback and mutates no caller or existing record. A failure
returns no partial record. Empty input produces count zero and positive-zero
metadata/result.

## Retained finite facts and exposure

Only descriptive outside-product receipts were consumed for this implementation.
The prepared Temurin25 source archive was identified by its reader as
53,031,373 bytes, SHA-256
`657dc2b53da098d8053f28284eb275a4394e05849fda89ea90ef8adc3a2b87a8`.
The receipt for `java.base/java/util/stream/DoublePipeline.java` records an
opaque entry hash and a bounded observation of `sum`, lines444..466. It supplies
the three-zero-value initialization and the per-input order: compensation
update before a separate simple addition. It does not establish traversal,
partition or callback invocation order for an arbitrary stream.

The two-helper receipt identifies
`java.base/java/util/stream/Collectors.java`, raw SHA-256
`72b8996a818ad9f29113160db1fde9ffffb869455bbf1b9922333f65635651dd`.
Its finite observations at lines720..727 and734..742 supply the scalar
correction grouping and final NaN/infinity selection. The original code here
uses three scalars and a completed record; it imports no Java body, array-alias
implementation, executable or generated dataset.

The retained receipts are:

- `jdk25-sum-method-facts-final.json`, 5,958 bytes, SHA-256
  `f4760a98deab91ddbfbe21b893408a276965df7b1795a0d80f9450a06c3bba61`.
- `jdk25-collectors-two-helper-facts-final.json`, 6,990 bytes, SHA-256
  `aa7f82c2d4550a066ead4ab7eab79b5c48c30bd5c23cd4f95f4b67bb02e6b5fb`.
- `java25-double-predicate-api-contracts-20261019.json`, 1,881 bytes, SHA-256
  `45889fcec7c0ab2914ba0cbb17b412b9ff4382a078139be3e441da6b4e18f073`.

The last receipt retains official versioned Java SE25 documentation for
[finite](https://docs.oracle.com/en/java/javase/25/docs/api/java.base/java/lang/Double.html#isFinite(double)),
[NaN](https://docs.oracle.com/en/java/javase/25/docs/api/java.base/java/lang/Double.html#isNaN(double))
and [infinity](https://docs.oracle.com/en/java/javase/25/docs/api/java.base/java/lang/Double.html#isInfinite(double))
categories. It supplies semantic predicates, not a compiled intrinsic, NaN
payload, prepared-binary linkage or execution-route proof.

Earlier readers retained GPL version2-only with Classpath exception notices
and their precise bounded source exposures. The caller receipt preserves its
metadata correction history; the helper receipt preserves an earlier failed
declaration admission. Those histories are not discarded. No foreign source-body,
archive, delegate or API lookup was performed in this
component assignment.
Historical notices/exposure remain; no clean-room, copyrightability or legal
rights-clearance assurance is made.

## Evidence and unfinished boundaries

Admission tests are original bounded policies. Selected numeric literals come
from the separately authored original
`compensated-sum-independent-vectors-20261019-v2.json`, 44,148 bytes, SHA-256
`b3d7064904a736d316ec1d1f85422ab33f988b3ca682fc934a881e96638f0d9d`.
Its exact-rational binary64 oracle has 16 controls and 62 finite input arrays,
each at most32 entries. The fixture author read no component implementation or
tests for that assignment. The original worksheet's first run stopped at its
pretty-JSON output cap and emitted no vector file. That failure remains retained.
The owner admitted a separate bounded second run changing only serialization
and output names; its sealed compact receipt is the numeric source used here.
The original worksheet is outside the product, SHA-256
`16146815bcb9a6465ab9ecd343c72d277263f4fa52a19e9083e7cb08d13a2dfc`.

Only a small literal selection is authored into tests. It distinguishes naive
addition, wrong correction grouping and wrong final correction sign; it also
covers ordered cancellation, subnormal/zero bits, capacity32, retained infinities,
later infinity fallback, and NaN when the separate simple total is finite. NaN
expectations use classification rather than a payload/sign promise. Test
helpers read getters and do not recompute the algorithm or import the worksheet.
These selected alternatives are not an exhaustive mutation or FMA claim.

The standalone std-only harness passes 16/16 tests in unoptimized and
opt-level3 modes; scoped rustfmt check passes. These comprise six admission/
immutability tests and ten numeric groups with 20 literal metadata selections.
No expected value was derived by running the candidate. The two compiler jobs,
two test harnesses and two formatting jobs each exited zero and stopped, with
their six owned PIDs confirmed absent. Their exact source/executable hashes,
commands, output and 1,200-second limits remain in immutable outside-product
receipts. The first formatter receipt retains its preformat test bytes; every
subsequent compiler, harness and check receipt binds the final Rust source.
Formatting named only the two new Rust files, with no retained component input.
No Cargo/shared target cache, environment, dependency or installed setting was
changed. Full public Cargo/Clippy integration and immutable cross-platform
qualification remain with the integration owner.

The enclosing collect traversal, encounter order, parallel partition/combination
plan and source-to-binary route remain unqualified. The future caller must
explicitly supply an order; these callbacks alone do not prove that order for
an arbitrary Java stream. This component implements no partition combiner,
target-amplitude transform, power recipe, optional amplitude adjustment, complete
normalization or RNG/default/named/world route. It leaves all existing ordinary
noise and deviation accumulations unchanged. Genuine vanilla fixtures and paired
generated-chunk comparisons remain zero; terrain/biomes/surfaces/caves/aquifers,
structures/features/neighbors and exact world-generation parity remain unproved.
