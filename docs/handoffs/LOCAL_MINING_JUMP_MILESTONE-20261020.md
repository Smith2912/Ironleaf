# Local mining and jump milestone

Base: 5fcd73d88af055870abf0a5451fbb272926bddc6. Fixture-only predecessor: 0ff4e61fe0b0ef3fed8fbfff7d35428e59acc233. This is original Rust development in an isolated local branch. No merge, deployment, live save, reference execution or new environment is authorized by this note.

## Behavior and authority

The latest valid PlayerInput received during Play loading is retained until the existing batch, loaded, position acknowledgement and output gates admit Play. Input grants no motion interval. Released input replaces held input. Held jump may repeat after landing, with a ten-earned-step cooldown. Controls, world reconciliation and discarded motion previews do not decrement it. Cooldown is part of the complete process-independent motion snapshot. It is persisted in version4 motion-only and version5 resource records, retaining exactly the same future jump eligibility after repeated checkpoint restoration. Old version1/2/3 records remain readable. A legacy timer is unknown: when both previous-held and current-requested bits are set, migration conservatively initializes ten remaining steps; otherwise zero. This preserves custody and avoids inventing immediate jump credit; it does not claim reconstruction of an absent historical timer.

The controlled cobblestone policy derives grounded and airborne STOP/full intervals from original bounded binary32 arithmetic. Default stone-pickaxe grounded full progress is 15 inclusive credits (START-relative delta14); matching STOP accepts at11 credits (delta10). Airborne progress is five times slower. A typed motion witness may retain a reachable target/tool/sequence and recompute deadlines from the ORIGINAL start using current authoritative ground state. It cannot refresh generic stale ownership. Discarded movement changes neither timing nor ownership. Legacy fixed policies remain grounded-only.

The full-progress delayed completion remains an explicit Ironleaf policy, not verified vanilla delayed-route parity. A retained-reference delayed-counter anomaly is unresolved. The completion service observes an already committed threshold before admitting its effect and owes the following movement interval; network packets never supply time.

Bounded historical mining diagnostics retain selected slot/item/wear, ground state, tick, start/ready/full deadlines, correction state and action outcome. At most eight additional mining progress reports are requested per connection; terminal diagnostics retain the last observation. These fields do not grant gameplay or reveal packet payloads/identities.

## Evidence and limits

Original RED fixtures failed for initial held input and held-jump repetition/cooldown. Subsequent focused sim and framed cadence tests passed. The joined library suite passed122 tests after adding jump/airborne-dig/early-finish/landing and atomic-discard regressions. The first implementation incorrectly reset cooldown on restore. Independent review rejected that change despite a green1615/0/1 suite; those tests/results remain historical and do not qualify the corrected save policy. Full final-commit checks and independent review are still required; consult their immutable receipts rather than treating this text as qualification.

The finite numerical module covers16 stock stone/cobblestone x hand/seven-pickaxe input pairs and selected modifier/float edges. It resolves NO complete block registry, item components or tag catalog. Only hand/stone-pickaxe cobblestone is joined to this yard. Water, effects, other tools/blocks and all-stat outcomes are not joined. The local source-free facts artifact LOCAL_MINING_STATS_FACTS-20261020.json records retained source identities and unresolved coverage. No reference source, JAR, assets or registry datasets are included in the product.

Slow mining's actual client cause remains unproved. Flat-floor rubberbanding, movement parity and complete client acceptance remain open pending a reviewed build and authorized client test. An authored yard is not genuine vanilla generation, crafting or a complete gather/craft progression. Generation parity remains independently unfinished; no new reference attempt is implied.
