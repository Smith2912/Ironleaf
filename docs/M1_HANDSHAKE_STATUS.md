# M1 handshake/status contract

## Source and evidence boundary

The historical [wiki.vg handshake specification, attributed to #mcdevs](https://c4k3.github.io/wiki.vg/Protocol.html#Handshake)
describes protocol VarInt, byte-prefixed UTF-8 address, unsigned big-endian port,
and a next-state selector. [Status packet fields](https://c4k3.github.io/wiki.vg/Protocol.html#Status)
describe an empty request, string JSON response and 64-bit ping/pong payload.
The [server-list ping document](https://c4k3.github.io/wiki.vg/Server_List_Ping.html)
describes the version/player/description JSON object and historical lifecycle.
These old documents do not establish 26.3 mappings. No implementation examples
or external source are copied. Public release metadata is recorded separately
in JAVA_26_3_DOSSIER.md; no protocol number was obtained during M1. M2 subsequently
verified identity 777 via official version metadata, without proving schemas.

## Independent profile boundary

Lead-owned ExperimentalSchema requires caller-supplied protocol number,
state/direction packet IDs, status/login selectors, frame caps, address caps and
JSON caps. Validation rejects negative numbers, ambiguous same-state IDs,
ambiguous selectors, invalid prefix caps and unrepresentable byte limits. These
are original invariants and policies. No built-in Minecraft numbers are guessed.
Target release selection remains evidence-required; experimental constructor
names and documentation distinguish supplied schemas from supported releases.

Session receives a bounded caller-owned slice, processes one complete frame and
returns consumed length with a handshake/status/pong event. Incomplete input
does not change phase. Parsing requires exact payload shape; status text is
structured data with independently checked bounds and JSON escaping. Phase
changes occur after validation and successful response construction. Errors
leave phase unchanged for caller policy; the caller must decide whether to close
and must bound retry/work budgets. No listeners, streams or wall-clock timers.

Strict protocol matching, exact UTF-8 validation, online<=maximum validation,
request-before-ping ordering and immediate response construction are original
policy choices pending version evidence. Historical status convention permits
an unknown protocol probe and notes timing differences; current exact matching
does not claim that historical acceptance behavior. Login is unsupported.
Rich chat components, favicons, player samples, compression, encryption,
authentication, configuration and play are absent.

## Parallel foundation slice

World restores original memory snapshots atomically after count, coordinate,
duplicate/default and capacity checks. Queue bounds commands, preserves pending
commands on simulation preflight rejection, and clears an accepted batch after
ordered event generation. Integration validates original envelope bytes before
enqueue and connects restored state to queued mutations. These are coherent
original infrastructure additions, not Minecraft disk formats or gameplay.

Compile evidence and independent reviews are recorded in VALIDATION.md after
integration. Test sources never execute under the current user restriction.
