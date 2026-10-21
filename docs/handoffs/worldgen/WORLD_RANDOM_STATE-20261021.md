# Finite Overworld world-seed and named-noise composition

This isolated successor of `86017ccfbb6787c872b2d6a271a7eb4836fff7ac`
connects the existing original seed, positional factory, MD5 and named normal
construction owners. The qualified origin producer and its comparison domain
are unchanged. No playable generation path is activated.

## Contract

`WorldRandomState::new` accepts only the explicit Overworld scope with
`legacy_random_source == false`. It owns up to 32 supplied noise definitions and
reserves a separate cache for up to 32 named positional factories. Duplicate
definitions, oversized capacities, legacy mode, Nether/End scopes and the two
Nether biome exception definitions return typed errors. Definitions are supplied
inputs, not an authenticated vanilla registry. A definition cannot be replaced
behind a cached instance. The owned definition vector is consumed on constructor
failure; this is an original Rust ownership policy.

The world seed passes through existing `Xoroshiro128PlusPlus::from_seed` and one
existing `PositionalXoroshiro::fork_from`, consuming two ordered parent words.
The immutable resulting factory is shared by derivation, without a shared mutable
world stream whose advancement could depend on cache insertion order.

`ResourceKey` requires literal ASCII `namespace:path` with nonempty parts and the
identifier character sets. It applies no default namespace, normalization,
truncation or Unicode substitution. Its finite maximum is 55 bytes, fitting the
existing single-block MD5 implementation including padding and bit length.
The only existing arithmetic-file change exposes that original digest helper
within the crate. MD5 constants, rounds, output serialization, octave arithmetic
and existing test vectors are preserved. The digest's first and second eight
bytes are separately interpreted as big-endian words before XOR with the raw
world factory words and the existing direct child constructor.

On a normal-noise cache miss, the resource-key child goes directly into the
existing `from_plan_xoroshiro` constructor with the owned unadjusted plan. It
does **not** acquire another positional fork first. On a named-factory cache
miss, the resource-key child instead supplies the two-word positional fork.
These caches remain separate even when their identifier bytes match.

`WorkCredits` separates resource-key hashes from the existing construction
credits. Existing `named_hashes` continue to count octave labels only. Named
factory construction charges two parent words; normal construction retains its
existing four parent words and actual bounded child draws. Cache hits consume
no credits. Normal construction stages all caller credits and publishes its
cache entry only after delegate success. Failed construction never consumes
caller credits or installs a partial entry. This bounded rollback/accounting
policy is original Rust policy, not Java failure behavior.

## Retained reference facts and original ownership

The reference-first index and manifest were read before study. Ordinary retained
files at private reference commit
`70d6596173e53d4191e0b815ccc6f1af45bda098` were read in bounded spans with
unchanged SHA256 bookends. The outer facts records retain the study details.

| Retained file | Bytes | SHA256 |
| --- | ---: | --- |
| `RandomState.java` | 7785 | `712f27706ff743e99e6d9306728f285e7762db7524767e85eba9d817fe9f5622` |
| `NoiseGeneratorSettings.java` | 10943 | `56ac5e990b10db132b582faff44d4f1c9c6beb49a0edd940e91f57c41f41f17c` |
| `Noises.java` | 6985 | `4823b437fab8438f3931d33de01d53a3c5086db870e07375132372b5f443af52` |
| `XoroshiroRandomSource.java` | 5188 | `5cc6b57e7ed14c3b9fdd9a6ec0152ee25d84458f81c1d6187720104ebe3a77dc` |
| `WorldgenRandom.java` | 3001 | `ffb9371b0779918e0f051aa6407387fe96418f077d29d0e54b4933148f67fef6` |

The facts establish the selected seeded algorithm, initial positional fork,
resource-key child route for noise construction and named-child positional
factory route. The Nether temperature/vegetation holder identities take separate
legacy seed-offset routes and are explicitly unsupported here. The density
compiler, contextual sampler binding, blended-noise legacy exception and End
island legacy stream remain separate unfinished work.

Original Xoroshiro, positional arithmetic, fixed-block MD5, normalization plans
and named Perlin/normal construction retain their existing authorship, exposure
records, commits and tests. No decompiled source, JAR, reference assets, registry
dataset or third-party server implementation is copied into this package.

## Validation and limits

Twelve authored integration tests cover key validation and the 55/56-byte
boundary, signed seeds using preserved numeric goldens, unsupported routes,
definition bounds/duplicates, exact constructor composition, stable cache-owner
identity, reversed insertion order, distinct caches, zero-cost hits and failures
without partial publication. Comparisons against existing delegates prove
composition and accounting, not independent Java numeric equivalence. Existing
MD5 vectors remain unchanged; no independent Java resource-key digest capture
or actual registry-provider linkage is claimed. Allocation-failure injection,
concurrent caches and transitive stack-peak measurement are not claimed.

This handoff is authored before compilation, formatting or test execution.
The exact immutable commit, source manifest, reviewed bounded checks and actual
results must be recorded separately before integration. The entire new package
is presently **SOURCE UNRUN**.

The genuine capture attempt at automation head
`a96746b5118f85df570bb35efb231d6ff1f1ef76` failed in initial provider ELF
inspection before Docker/Java by the actual returned failure and source order.
It produced no chunk TAR. Genuine vanilla comparison pairs remain zero and
mismatches remain unmeasured. World-level arithmetic composition is not terrain,
biome, surface, cave, aquifer, feature, structure or neighboring-chunk parity.
The density pipeline and actual native chunk-generation integration remain
unfinished. Publication, reference attempts, deployment and saves stay with
their existing owners.
