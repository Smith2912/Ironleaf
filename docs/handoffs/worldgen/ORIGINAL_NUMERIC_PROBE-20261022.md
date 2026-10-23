# Fixed original Rust numeric producer

Source-only candidate based on qualified commit
`d71609534cd3b6e765427785c0560f4a2e778812`. This example composes existing public
Ironleaf APIs; it adds no noise arithmetic, dependency, test-only access or core
API. It is not an official Java fixture or a vanilla parity result. It activates
no server generator and reads or writes no saved world.

The original producer has no input arguments or input files. Its fixed domain is
five seeds in order: `i64::MIN`, `-1`, `0`, `1`, `i64::MAX`. Each seed samples these
six block-coordinate points, in order:

| X | Y | Z |
| --- | --- | --- |
| 0 | -64 | 0 |
| 0 | 319 | 0 |
| 1 | 0 | -1 |
| -1 | 63 | 1 |
| 16777217 | 64 | -16777217 |
| -30000000 | 255 | 30000000 |

For each seed and point, seven named values precede six raw values. Named order
is `minecraft:overworld/temperature`, `minecraft:overworld/vegetation`,
`minecraft:overworld/continents`, `minecraft:overworld/erosion`,
`minecraft:overworld/ridges`, `minecraft:overworld/ridges_folded`,
`minecraft:overworld/base_3d_noise`. Raw order is `minecraft:offset`,
`minecraft:temperature`, `minecraft:vegetation`, `minecraft:continentalness`,
`minecraft:erosion`, `minecraft:ridge`. There are exactly 390 value rows.

Six noise plans come from `normal_router_noise`; their public metadata keys must
match the output names. One `WorldRandomState` owns all six cache entries per
seed. The six named programs come from `normal_router_program` and bind/sample
that same state with an eight-node visit cap. Raw sampling calls the cached
existing `NormalConstruction.sampler.sample` at the exact block coordinates
promoted to f64, with no density scaling or shifting. Base3D constructs the
qualified `NormalOverworldBase3d` once per seed and calls its explicit **scalar**
sampler with a 40-layer cap. It is not a native-volume comparison. Construction
credits use existing qualified finite allowances; the producer does not increase
any library limit or pretend to refund construction work.

Output is ASCII JSONL with LF line endings, at most 128 KiB, staged completely in
one fallibly reserved bounded buffer before stdout publication. Errors and
nonfinite samples return failure without publishing the staged document. A
stdout failure returns failure; a consumer must reject partial framing. There
are exactly 392 lines: one header, 390 values and one completion footer. The
distinct schema is `ironleaf-original-numeric-v1`. The selected base3D sampling
mode is scalar, as bound by this fixed producer and the external input contract.

The exact header is
`{"kind":"header","schema":"ironleaf-original-numeric-v1","expected_values":390,"float_format":"raw-ieee754-binary32"}`.
Each value has exactly `kind: sample`, `family` (`named_input` or `raw_noise`),
`field` (the exact names above), `seed` (canonical signed decimal **string**),
integer `x`, `y`, `z`, and `bits` (eight lowercase hexadecimal f32 bits, including
signed zero). No row index is emitted; strict tuple order identifies each row.
The exact footer is `{"kind":"complete","values":390}`. Decimal string seeds
preserve extreme seed identities without conversion through an IEEE double.

An external controller must bind exact source commit/tree, compiler/toolchain,
optimized binary and captured output SHA256 identities. There is deliberately
no new SHA implementation or self-attested binary/source identity in this
producer. Its controller must enforce the fixed tuple domain, row order, exact
framing, finite f32 bits, ASCII/byte cap, exit status and complete stream capture.

At source freeze, formatting, compilation, lint and extraction are **NOT RUN**.
The next proposed checks are scoped formatting, strict world-example Clippy and
one optimized real 390-value extraction with strict external framing validation.
No previous component suite needs to rerun for this new example-only composition.
Genuine numeric comparison is **NOT RUN** and requires a separately approved
official fixture. The accepted genuine origin diagnostic remains unchanged; full
terrain generation, native default integration and vanilla parity are unfinished.
