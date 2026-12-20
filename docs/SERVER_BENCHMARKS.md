# Server performance measurements

## Reproduce

BuildKit uses the Dockerfile-specific context filter for the test modules. Run on a Linux x86-64-v3 host with at least four logical CPUs. The image contains a Rust release test executable and an independent Python driver. It needs neither a server account nor a world.

```sh
docker build -f tools/performance/Dockerfile -t ironleaf-benchmark .
docker run --rm --network none --read-only --cap-drop ALL \
  --security-opt no-new-privileges --pids-limit 512 --memory 24g --cpus 24 \
  ironleaf-benchmark --full
```

Pass `--verify-regions` in place of `--full` for the short CI check of both layouts. The driver also accepts a path to the unmodified release test binary. Each output line beginning with `PERF_JSON` contains one JSON object. The final `complete` event lists failures through 64 clients. Read each tier's `end` or `aborted` event as well for the maximum verified population. The server runs as an unprivileged user, reads a small set of benchmark variables, uses synthetic allowlisted profiles and binds only to an ephemeral IPv4 loopback port. The fixture has no path for opening an existing save. The administrator-facing server and its player limit are unchanged.

## Measurements

* **Unexplored terrain** uses a new seed-0 world in a fresh process each time. The target is chunk (412, −300). Both tests use the same CPU affinity, up to 24 logical CPUs. Both require an empty 27×27 area before teleport, all 729 chunks loaded afterward and no pending lighting. The 104 border chunks support lighting. The 625 visible chunks cover the full 25×25 square.
* **Queue time** measures from immediately before teleport to the first, ninth, 201st and 625th compressed chunk committed to the outbound queue. Simulation runs during generation. Feedback is immediate. This fixture retains its original one-millisecond pause between polls for comparison with earlier commits. No socket runs in this test.
* **TCP completion** measures a separate teleport, including movement, compression, socket delivery, client decompression and the final batch acknowledgement at the server. The client independently checks all 625 coordinate pairs. The server uses the listener's bounded streaming retry policy. During active delivery it yields to peer I/O after each pass, with up to two immediate retries before returning to timed polling. It shares the CPU quota with the server in this test. Neither timing includes initial process startup, public network latency or client rendering. Subtracting the two tests does not isolate the cost of networking.
* **Lifecycle** uses three fresh child processes. Boot requires the readiness message and a successful loopback connection. Stop runs from sending the stop command until process exit. These timings include test initialization and an in-memory world. They exclude image startup, production authentication, disk restore and final save writes.

## Multiplayer load

The workload follows [Pumpkin's published 26.3 benchmark](https://docs.pumpkinmc.org/about/benchmarks). This is an independent implementation. It uses protocol 777 with compression at 256 bytes, seed 42, normal Overworld generation, view and simulation distance eight, natural spawning and the standard world tick. Clients finish login and configuration, confirm positions, mark themselves loaded, acknowledge batches and answer keepalives. Each client sends position, rotation and a swing every 50 ms using TCP_NODELAY. Its 0.1-block circle advances by 0.06 radians starting at 0.37 times its zero-based index. Ironleaf uses the protocol's swing packet ID (0x2E). The 0x0D mentioned on the comparison page is a different packet in this implementation.

The full run assigns 2 and 8 server CPUs to a shared spawn, then 16 to eight regions on a 4×2 grid 8,192 blocks apart. The grid starts at (0.5, 120, 0.5). The full run measures 20, 50 and 64 connected clients, then 100, 150, 200 and 250 in the test fixture if earlier steps succeed. The join packet advertises at most 64 throughout. Above 64 only the isolated coordinator accepts additional synthetic profiles. These rows are labeled stress_only and do not establish that the live admission path can serve that population. The server and its clients run in separate processes with disjoint CPU affinities, grouping siblings where Linux reports them. They share the machine and its memory quota. A CPU quota does not guarantee physical isolation.

A joining client receives a roster of the other players. For synthetic admissions above 64 the driver tracks that initial prefix separately, up to 3,024 frames. It drains the prefix in order before sampling. All subsequent frames and all ordinary clients have the same 1,024-frame backlog check. Samples include the largest initial queue (`max_join_frames`) and the highest backlog observed by the socket pump during measurement (`peak_backlog`). The test aborts on overflow. One bounded login thread handles the loopback handshake and configuration for up to 16 pending admissions in FIFO order. Only the world thread admits players. Each pump allows up to eight nonblocking writes per connection, collecting whole frames up to a 64 KiB target per write. A partial write or an unavailable socket yields immediately.

The first 20-client step keeps the default cramming threshold of 24. Placing 25 or more bodies in a 0.1-block circle triggers cramming damage. Only in this disposable test world, the fixture sets the threshold to 256 when the 25th client would share a circle (client 193 in the eight-region case). Every sample reports the threshold as `max_cramming`. Body collision checks, push forces, mob damage and other rules stay active. This deviation affects comparisons with other implementations.

Measurement waits until every client has received all 289 expected chunks, acknowledged the view and entered Play. The server resets counters, then runs eight seconds of movement. Tick percentiles and average tick time use the latest 100 completed world ticks and nearest ranks. The setup, simulation and synchronization averages use the entire eight-second measurement window. The test separately times event processing, entity updates, sounds, player vitals, packet encoding and distribution to viewers inside synchronization. The stage averages are useful for locating work. Their longer window means they can differ from the latest 100 ticks. TPS uses actual start-to-start intervals. Packet handling and socket writes outside the world tick affect process CPU and cadence. The final three seconds determine CPU utilization from the server's user and system CPU time divided by wall time and allocated logical CPUs. Memory comes from Linux VmRSS and proportional PSS where available. Queue and movement counters distinguish a completed sample from a stalled or reduced workload. An incomplete step ends that tier and remains visible in the logs.

### Interpretation

This fixture exercises Ironleaf's real simulation, chunk queues, movement handlers and protocol encoders. Its offline login transport, in-memory world and test-only client limit differ from a public Railway game. Regions use server teleports. The measurement warms terrain in memory before each steady sample. Pumpkin's published setup uses pre-generated disk terrain and a Ryzen 9 9950X. These differences and the servers' different levels of feature coverage prevent a head-to-head performance claim. A valid ranking would require both servers on the same host, the same gameplay workload and a common external observer.

