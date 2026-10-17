# M11 narrow original handshake/status candidate

Historical candidate policy below is superseded by M52_STATUS_DISCOVERY.md and
M53_STATUS_VERSION_AND_EARLY_PING.md: the opt-in 26.3 candidate supports bounded
status version independence and exact ping-first echo, based on finite
parent-supplied wire observations and original regression execution. Generic
sessions and nonstatus authentication/version gates remain
strict. All other historical uncertainty/provenance limits remain applicable.

## Evidence boundary

This milestone is a narrow candidate adapter, not blanket Java 26.3 support.
Parent-authorized bounded factual excerpts may inform original code; generated
datasets, implementations, decompiled source and full schema JSON are not imported.
Derived references remain unverified and rights/provenance limits remain in
[PACKET_EVIDENCE_LEDGER.md](PACKET_EVIDENCE_LEDGER.md). No network exchange,
server/client, test body, compiler, installation or runtime is executed by this
worker. The parent supplied bounded pinned field excerpts after the initial API
review, followed by bounded string-measurement/framing prose facts. Familiarity
does not substitute for those supplied details.

## Existing original session review

Read `ironleaf-java/src/profile.rs`, `session.rs`, `status.rs` and `lib.rs`
read-only. The generic experimental parser already validates an entire framed
payload before phase change, returns borrowed handshake address/port, checks
exact supplied protocol and trailing bytes, rejects login explicitly and reports
closed after pong. Incomplete frames and all returned errors preserve phase.
Response generation checks escaped JSON byte/unit and actual frame sizes before
fallible reservations, then constructs response/pong before phase commit.

The structured JSON is authored policy: version name/protocol, online/maximum,
empty samples and plain description text, with strict escaping. It permits no raw
JSON/player samples and rejects online greater than maximum. Such policy is not
established by metadata or an extractor's primitive name. Receive-buffer size,
transport, deadlines, encryption/compression, login, authentication, configuration
and play remain outside this parser.

## Candidate boundary and policy differences

Keep `schema_for_target` and `Session::new_for_target` evidence-blocked. A separate
explicit candidate constructor pins only reviewed identity/IDs/fields,
retain independent application caps and expose unsupported intentions rather than
pretend login/transfer works. The existing generic schema has status/login only;
candidate intention 3 requires explicit unsupported-transfer handling or a clearly
documented distinct error, without implementing transfer. Candidate-specific
selection must not silently change the generic experimental contract.

| Item | Existing original behavior | Evidence/policy work before candidate freeze |
| --- | --- | --- |
| Packet identity | Caller supplies IDs in generic schema | Candidate pins reviewed directional IDs only; no gameplay resolver enablement |
| Handshake protocol | Exact supplied i32 VarInt match | Candidate metadata 777; version-discovery mismatch remains rejected original policy |
| Address | Borrowed standard UTF-8 with independent caps | Candidate 255 UTF-16 units/765 bytes from parent-supplied prose; malformed UTF-8 rejected |
| Port | Unsigned big-endian u16 | Parent schema confirms width/order; no inferred port normalization |
| Intentions | Generic status/login; others invalid | Candidate 1 status, 2 UnsupportedLogin, 3 UnsupportedTransfer; no authentication/transfer |
| Request | Exact empty payload | Candidate ID 0 empty; repeated/early sequencing remains strict original policy |
| Response | Escaped structured JSON, VarInt byte length | Candidate max 32767 units/98301 bytes with optional smaller byte cap; original JSON key/count/sample subset |
| Ping/pong | Signed big-endian i64 and byte echo | Candidate layout confirmed; echo/units/timing/closure separate authored policies |
| Framing | Generic body/prefix caps | Candidate three-byte prefix/body max2097151, optional smaller body cap; caller receive buffering still required |
| Phase/allocation | Transactional state, fallible response preflight | Source reviewed; fixture status below, no runtime acceptance inferred |

## Parent-provided bounded field evidence

The parent cross-checked mj41 `bb8bb65f2eb6b959ee5661c8925eef11a67e2104`
`packet_schema.json`/`packets.json` against DallasCarraher
`924e26d6b3bb8f97a5d1e73d6190b09879c2e1e2` `protocol.json` and supplied only
the relevant field facts. This reviewer did not fetch those complete files.

| Source locator | Retrieval/evidence custody |
| --- | --- |
| [mj41 pinned tree](https://github.com/mj41/mc26-data/tree/bb8bb65f2eb6b959ee5661c8925eef11a67e2104), named `packet_schema.json` and `packets.json` | Parent-provided bounded excerpts; JSON directory URL is not guessed; worker did not retrieve full files |
| [Pinned protocol prose](https://raw.githubusercontent.com/mj41/mc26-data/bb8bb65f2eb6b959ee5661c8925eef11a67e2104/docs/protocol.md) | Worker retrieved in M10; parent supplies final bounded encoding/cap facts in M11 |
| [Dallas pinned protocol locator](https://github.com/DallasCarraher/minecraft-data/blob/924e26d6b3bb8f97a5d1e73d6190b09879c2e1e2/data/pc/26.3/protocol.json) | Exact path/revision parent-provided; URL constructed from that locator, not retrieved by this worker |

Excerpt custody/review date is 2026-10-11. Matching official metadata and agreement
on fields cannot erase shared bytecode/data derivation or prove redistribution
rights. The small factual lookup authorization is not a dataset grant.

- Handshake serverbound ID 0: protocolVersion VarInt; hostname string with stated
  max 255; unsigned 16-bit big-endian port; VarInt intention enum 1 STATUS,
  2 LOGIN, 3 TRANSFER. LOGIN/TRANSFER direct to login, which remains unsupported.
- Status serverbound ID 0 is empty; clientbound ID 0 carries JSON string with
  stated max 32767. Serverbound ping/clientbound pong ID 1 each carry signed
  64-bit big-endian `time`.
- The secondary agrees on IDs/field shapes but omits caps/enum. Its legacy 0xfe
  branch is absent from the modern table; legacy remains explicitly unsupported.

Parent-supplied pinned protocol prose defines UTF-8 strings with nonnegative
VarInt byte lengths, bytes no greater than three times the declared maximum and
Java String.length UTF-16 units no greater than that maximum. This yields hostname
255 units/765 bytes and JSON 32767 units/98301 bytes. It describes signed32
VarInts as up to five low-seven-bit-first continuation groups, two's complement
without ZigZag. Outer uncompressed length is one to three bytes, body 1..2097151
including packet ID/payload but excluding prefix; frames may fragment/coalesce.
The secondary generic schema does not independently establish these caps.

Field layout alone establishes neither echo nor timestamp units/timing. Strict
protocol match, request/ping sequencing, echo and close-after-pong remain original
adapter policy unless separate evidence establishes release behavior. Legacy
0xfe handling is absent; the adapter does not support legacy list ping.

## Final candidate source review

Reviewed frozen `candidate.rs`, the private `Session::new_with_transfer` route,
transfer error handling and module export read-only. No blocking production issue.
`Java26_3StatusCandidate` is explicit opt-in and keeps its Session private. Zero
or above-reference body/JSON byte caps reject construction; lower caps are allowed
hardening policy and can reject otherwise valid candidate input. Fixed IDs/caps
and metadata protocol construct the generic schema with private transfer 3.
Selector aliases/negative values validate before session construction. Generic
experimental sessions keep no transfer selector and their previous rejection;
target resolution still fails closed.

The existing count/escape/frame sizing pass remains before response allocation,
and output allocation/payload validation precede phase commit. Address borrows
input; responses are owned. No socket, deadline, receive-buffer accumulator or
compression/encryption is added.

Reviewed all eight `crates/ironleaf-java/tests/java26_3_candidate.rs` fixture
bodies read-only; no source blocker. The authored literal handshake's eight-byte
body includes ID, two-byte protocol VarInt, address, big-endian port and selector;
coalesced input consumes one frame. Fixtures inspect structured response payload
and signed i64 extrema echoes, test closed/strict ordering, explicit login/transfer,
protocol mismatch and target fail-closed, and preserve phase across transport
truncation versus malformed complete payloads.

Independent hostname budgets include exact 255-unit/765-byte BMP input and
supplementary-scalar unit counts, plus malformed standard UTF-8. Response fixtures
use exact/one-short escaped byte and frame caps and exact/one-over 32767 JSON units;
invalid counts and oversized output preserve request phase. Vectors are original
authored sources, not captured/generated traffic. No assertions executed and no
allocation-fault or network compatibility evidence is claimed. Candidate source
and fixture review is complete; runtime compatibility remains unverified.

Next gate is a finite, field-level candidate review with bounded pinned excerpts,
not extraction or import of 235 packets. A later owner-authorized status exchange
would support only its observed scenario. Candidate agreement with historical
1.12.2 shapes does not establish 26.3 malformed-input or transition behavior.
