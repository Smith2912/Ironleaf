# Original explicit positional random foundation

`positional_random` reuses the original `Xoroshiro128PlusPlus` owner. It supplies
one integer coordinate-word function and an immutable two-word factory. It does
not select a generator, dimension, named stream, world seed or sampling schedule.
There is no string-hash API or persistent-format change.

## Pinned finite facts

The separate fact reader admitted private reference repository
`Smith2912/minecraft-server-reference`, ID1414713690, commit
`70d6596173e53d4191e0b815ccc6f1af45bda098`. Its bounded relay for only
`Mth.getSeed(int,int,int)`, lines336–341, is
`positional-coordinate-seed-finite-facts-20261019.json`, 10,953 bytes, SHA256
`06687d8859e4d30664a87aa0dcb7fd59a393804a6a4c0e00afbde208f1384912`.
The exact Mth source was27,784 bytes, Git blob
`796921f1122e47d2327a34f973c305b3a87576dc`, SHA256
`9fb5c751e4e199208b9e235f5a5c96886e757110cbdb1b644b6005d9a2e3a77c`.
Only that complete six-line method was interpreted; other overloads, helpers,
callers and bodies stayed excluded. An initial locator failed before rendering
any body line. A fresh admission and corrected optional-final parameter locator
succeeded; both admissions and the initial failure remain preserved.

The retained original `xoroshiro-facts-70d65961.json` relay, 23,817 bytes, SHA256
`4e32893d1e4a19b85fe7189159d35169d156db25c76ea2e0a9ec37b04592f519`,
already qualifies wrapper fork/storage/direct-seed facts at
`XoroshiroRandomSource.java:36–44,116–144`. Those bodies were not reopened for this
component. No foreign body, asset, registry dataset or executable is imported.
These finite mathematical facts support original implementation; the exposure
record does not establish a legal clean-room or rights-clearance guarantee.

## Numeric and ownership contract

All signed32 coordinate patterns are admitted. X multiplication wraps at32 bits
before sign-preserving widening; Z widens before its64-bit product, and Y sign
extends. Their combined word is weighted with wrapping64 products/addition. The
final signed arithmetic shift returns a value within `[-2^47,2^47-1]`. No
uniformity, collision-freedom or cryptographic property is claimed.

Factory construction stores raw low/high words, including an all-zero pair.
`fork_from` consumes exactly two full parent draws in low/high order. `at`
combines the coordinate word only with factory low; `for_seed` combines one
supplied seed bit pattern with both factory words. Both routes construct children
through the existing direct-state owner, so its all-zero normalization occurs
only at child construction. They never run the mixed64-to128 seed upgrade.
Factory methods do not change stored factory words or select caller seeds.

## Evidence and remaining work

Independent literal arithmetic fixtures and complete integrated qualification
must be recorded against the final commit. Source arithmetic or synthetic vectors
are not official Java output, a generated chunk, or universal vanilla parity.
Actual world/named-stream selection, complete string hashing, parameter/octave
recipes, normalization-factor derivation, density, terrain, biomes, surfaces,
caves, aquifers, structures, features and neighbors remain unfinished or
unverified. Default generation and the controlled gameplay yard are unchanged.
