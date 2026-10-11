# Unchanged M66 HTTP candidate: parent qualification receipts

This records parent-reported separate-worker evidence. The source worker did not
perform these network/native executions. The seven M66 SHA256SUMS entries remain
unchanged; their inventory was independently checked here. No qualified scratch
source, README, manifest or lockfile was rewritten for this receipt.

Parent reports exact unchanged source passed offline compile/link, format,
Clippy, four units, pure policy fixtures and thirteen isolated runtime cases.
That run observed19 loopback HTTP requests, one rejected TLS handshake and zero
proxy connections. Cancellation requested100ms returned1037ms after a delayed
response: cooperative cancellation is not immediate abort. A body timeout at
10001ms mapped to Body before the deadline check. Send and chunk failures can
map to Request/Body before cancellation/deadline reporting. A held stale body
keeps its permit, and borrowing bytes does not bound subsequent parser work.

An additional twelve unchanged-candidate fixtures passed in4.704s:

- Trusted CA with wrong hostname: Request at35ms, zero HTTP requests.
- Withheld TLS: Request at2001ms; withheld body: Body at2079ms.
- Dropped future: peer closure observed and all eight permits reusable.
- Loopback verify: exact GET path
  /session/minecraft/hasJoined?username=Fixture_User&serverId=-a&ip=2001%3Adb8%3A%3A1,
  no Authorization header, yielding UntrustedBody.
- Identical duplicate Content-Length: Head; conflicting duplicate: Request;
  comma-list: Head. These classifications include underlying library behavior.
- 32/33 normalized header values: success/Request;8192/8193 normalized header
  bytes: success/Head.

The additional run observed20 loopback connections,18 HTTP requests and zero
proxy connections. Parent reports the network-none container was removed and
all seven hashes were unchanged. The separate qualification container's actual
limits were512MiB, one CPU,64 PIDs,128 descriptors and16MiB tmpfs.

Unresolved gates: reqwest/hyper-util's default blocking DNS/NSS task cannot be
proven terminated when its future is dropped; Tokio abort cannot stop an already
started blocking resolver. This needs an owned cancellable resolver or killable
helper with awaited termination. Header bounds apply after library allocation,
not before allocation. Cancellation/deadline checks are cooperative. These
receipts do not prove production-network behavior, online authentication, JSON
identity validation, connection binding or admission. LoginGate remains closed.
