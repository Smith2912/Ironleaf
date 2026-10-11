# M68 original level setup assembly

Six bounded codecs from the [finite parent relay](M68_LEVEL_SETUP_FACTS_RELAY.md)
now connect to the same trusted candidate host. Initial payload order is:
Join32, Difficulty0a, Abilities41, Selected6b, Position49, Border2c, Clocks73,
DefaultSpawn63, Loading27, TickState82, TickSteps83, CacheCenter60, Content12,
BatchStart0c, Chunk2e, Finish0b. This selected ordering retains the known relative
level-role constraints. It remains an original candidate sequence, not a complete
reference transcript or validated client startup. Other omitted roles still need
applicability/omission evidence. The initialized original world is dry; rain is
not staged. Radius stays in Join with no initial change61. Health6a remains a
separate one-time loaded-tick payload as documented for M67.

Difficulty is original Normal2/unlocked. Border is stationary diameter16 at the
actual editor's chunk center (chunk coordinate times16 plus8), remaining0ticks,
absolute maximum33554432 and warnings0. These are original one-chunk setup
policies, not stock defaults or a world-border enforcement implementation. Existing
model geometry/reach/collision still enforce its one editor independently.

Default spawn is the current model actor cell at bootstrap construction, dimension
minecraft:overworld, yaw/pitch0; teleport retains the same authoritative fractional
position. The existing model keeps the actor cell equal to floored fractional
position. Checked packing adds a horizontal26-bit bound; previously structurally
valid global-i32 chunk extremes can now be refused. The bound prevents aliasing;
it does not establish client admission or a Minecraft world border. Constructor
refusals preserve caller projection credits.

Clock entries enumerate every entry of the candidate profile's world_clock
registry with direct IDs, currently the single minecraft:overworld holder. The
fixed list has capacity4 and rejects duplicate IDs. Every clock begins at total0,
partial0 and paused rate0; overworld gameTime is0. These honest initialization
values add no ongoing clock owner. Tick control advertises20/unfrozen/steps0 as
original initial controls; no real-time20Hz scheduling or tick-step execution is
claimed. Future initialized clocks require actual state ownership before dynamic
updates or broader compatibility claims.

All six payloads are preencoded before chunk projection, packet copies and the
sole external credit commit. Checked aggregate staging includes16 initial
payloads plus held health within256KiB. Component logical caps and work credits
remain separate from process RSS. The production workspace still uses only std
and internal crates, forbids unsafe code and preserves its four Clippy denies.
The separately isolated native candidate and qualified HTTP scratch are outside
this graph. Authentication, active configuration completion, transport/cipher
qualification and client acceptance remain gates; network admission stays closed.

Format, locked offline all-target check, no-run linking and warnings-denied
all-target Clippy passed on installed Rust/Cargo1.99.0. All766 original tests
passed across128 nonempty binaries, zero failed or ignored: nine added bodies
are eight level codec bodies and one packed-spawn refusal body. Existing five
bootstrap and two coordinate bodies and all complete helpers were reviewed with
the full production, export and docs through the four teams. These are original
synthetic tests, not native/game/reference/network/client execution.

Validation used jobs2, incremental off, deadlines60/180/240/180/180seconds with
five-second kill grace, serial offline tests, an owned empty-afterward TMPDIR,
2GiB virtual-address/128MiB file/256-descriptor per-process bounds. Logs:
/tmp/ironleaf-{fmt,check,link,clippy,tests}-m68.log. The scratch candidates remain
outside this production graph; these results confer no native or HTTP qualification.
