# Server performance measurements

## Results at a glance

On the four-vCPU runner used for the [startup comparison](#stronghold-searches-and-startup), the median time from a fresh teleport to delivery and acknowledgement of all 625 chunks was **985 ms**. The [isolated Railway run](#railway-with-24-vcpus-and-24-gb) measured **1,249 ms** on an earlier revision. Some hosts delivered a full view in under one second. That result is not yet consistent across machines.

See the [measurements](#phase-7-measurements) for controlled comparisons, [moving clients](#moving-clients-on-two-server-vcpus) for tick times and the [raw dataset](server-benchmarks-20261220.jsonl) for individual trials, including failed load steps.

## Reproduce

BuildKit uses the Dockerfile-specific context filter for the test modules. The example uses 24 logical CPUs and 24 GB on Linux x86-64-v3. The image contains a Rust release test executable and an independent Python driver. It needs neither a server account nor a world.

```sh
docker build -f tools/performance/Dockerfile -t ironleaf-benchmark .
docker run --rm --network none --read-only --cap-drop ALL \
  --security-opt no-new-privileges --pids-limit 512 --memory 24000000000 --cpus 24 \
  ironleaf-benchmark --full
```

On a smaller host, adjust the CPU and memory limits. The driver skips a tier when it cannot reserve a separate CPU for clients. The four-vCPU Docker measurements used `--memory 13g` and the runner's available CPUs. Choose flags after the image name.

| Options | Trials per cold path | Load tests |
| --- | ---: | --- |
| `--qualify` (image default) | 0 | Requires 24 CPUs. Both one shared spawn and eight regions through 250 clients on 16 server CPUs, eight client CPUs. Each tier starts with a fresh world. |
| `--full` | 5 | 2 and 8 server CPUs at a shared spawn, 16 across eight regions |
| `--full --verify-regions` | 5 | Same tests plus eight regions on 2 server CPUs through 64 clients |
| `--verify-regions` | 1 | Mandatory 64-client checks in both layouts. With four available CPUs, also run both layouts through 250 clients three times as a timing control. |

The control reserves two CPUs for the server and two for clients. The `control_start` and `control_end` events delimit each fresh run. The `qualified` field requires every 20–250 step to pass the same checks used on Railway, including all three 250-client windows. Read this separately from the CI result. A timing miss on this additional shared-runner test is reported without gating unrelated PRs. Socket, protocol and roster failures still fail the job. A passing four-core control cannot certify Railway performance.

The driver also accepts a path to the unmodified release test binary. Each output line beginning with `PERF_JSON` contains one JSON object. The final `complete` event requires 64 clients for the two- and eight-CPU comparison tiers. Each 16-CPU qualification tier requires every step through 250. The driver records failed steps and continues collecting larger populations after a timing miss. Socket and roster errors still abort that tier. A `skipped` tier supplies no evidence for that target. Read each tier's `end` or `aborted` event as well for the maximum verified population. The server runs as an unprivileged user, reads a small set of benchmark variables, uses synthetic allowlisted profiles and binds only to an ephemeral IPv4 loopback port. The fixture has no path for opening an existing save. The fixture leaves the server's 64-player admission limit in place and adds no player-facing benchmark command.

## Measurements

* **Unexplored terrain** uses a new seed-0 world in a fresh process each time. The target is chunk (412, −300). Both tests use the same CPU affinity, up to 24 logical CPUs. Both require an empty 27×27 area before teleport, all 729 chunks loaded afterward and no pending lighting. The 104 border chunks support lighting. The 625 visible chunks cover the full 25×25 square.
* **Queue time** measures from immediately before teleport to the first, ninth, 201st and 625th compressed chunk committed to the outbound queue. Simulation runs during generation. Feedback is immediate. This fixture retains its original one-millisecond pause between polls for comparison with earlier commits. No socket runs in this test.
* **TCP completion** measures a separate teleport, including movement, compression, socket delivery, client decompression and the final batch acknowledgement at the server. The client independently checks all 625 coordinate pairs. The server uses the listener's bounded streaming retry policy. During active delivery it yields to peer I/O after each pass, with up to two immediate retries before returning to timed polling. The client and server share the CPU quota in this test. Neither timing includes initial process startup, public network latency or client rendering. Subtracting the two tests does not isolate the cost of networking.
* **Lifecycle** uses three fresh child processes. Boot requires the readiness message and a successful loopback connection. Stop runs from sending the stop command until process exit. These timings include test initialization and an in-memory world. They exclude image startup, production authentication, disk restore and final save writes.

## Multiplayer load

The workload follows [Pumpkin's published 26.3 benchmark](https://docs.pumpkinmc.org/about/benchmarks). This is an independent implementation. It uses protocol 777 with compression at 256 bytes, seed 42, normal Overworld generation, view and simulation distance eight, natural spawning and the standard world tick. Clients finish login and configuration, confirm positions, mark themselves loaded, acknowledge batches and answer keepalives. Each client sends position, rotation and a swing every 50 ms using TCP_NODELAY. Its 0.1-block circle advances by 0.06 radians starting at 0.37 times its zero-based index. Ironleaf uses the protocol's swing packet ID (0x2E). The 0x0D mentioned on the comparison page is a different packet in this implementation.

The eight regions form a 4×2 grid spaced 8,192 blocks apart. The grid starts at (0.5, 120, 0.5). The full run measures 20, 50 and 64 connected clients, then 100, 150, 200 and 250 in the test fixture if earlier steps succeed. The join packet advertises at most 64 throughout. Above 64 only the isolated coordinator accepts additional synthetic profiles. These rows are labeled stress_only and do not establish that the live admission path can serve that population. The server and its clients run in separate processes with disjoint CPU affinities, grouping siblings where Linux reports them. They share the machine and its memory quota. A CPU quota does not guarantee physical isolation.

A joining client receives a roster of the other players. For synthetic admissions above 64 the driver tracks that initial prefix separately, up to 3,024 frames. It drains the prefix in order before sampling. All subsequent frames and all ordinary clients have the same 1,024-frame backlog check. Grouped player updates still count each wire frame. The limit applies when packets enter the queue, even between socket writes. Samples include the largest initial queue (`max_join_frames`) and the highest backlog observed by the socket pump during measurement (`peak_backlog`). The test aborts on overflow. One bounded login thread handles the loopback handshake and configuration for up to 16 pending admissions in FIFO order. Only the world thread admits players. Each pump allows up to eight nonblocking writes per connection, collecting whole frames up to a 64 KiB target per write. A partial write or an unavailable socket yields immediately.

The first 20-client step keeps the default cramming threshold of 24. Placing 25 or more bodies in a 0.1-block circle triggers cramming damage. Only in this disposable test world, the fixture sets the threshold to 256 when the 25th client would share a circle (client 193 in the eight-region case). Every sample reports the threshold as `max_cramming`. Body collision checks, push forces, mob damage and other rules stay active. This deviation affects comparisons with other implementations.

The server processes every input. It combines repeated visual swings from the same player within a tick into one animation, delivered with that tick’s movement. Attacks and block actions remain separate. `swings` counts inbound swings while `swing_ticks` counts non-dead actors with a pending animation on each tick before simulation. Each receiver reserves room for three frames per other player in its dimension and 64 control frames before accepting optional entity updates and terrain. A streaming pass may serve up to four different clients within the same five-millisecond budget.

Movement and swing delivery uses the server view radius plus one chunk. Players crossing chunk boundaries send absolute positions, and observers entering range get a fresh baseline before subsequent relative motion. Roster and channel limits are unchanged. The loopback fixture checks the tick deadline after at most 16 sockets or one millisecond of a sweep, then resumes at the next socket. A slow tick (40 ms of work or 75 ms between starts) pauses speculative terrain refills for 100 ms. Lighting, completed results and demand loads still progress. The shipping Tokio listener schedules peers separately. It yields after 64 inbound frames or one millisecond of input and limits each write pass to 64 KiB or one millisecond at drained segment boundaries. A single operation can exceed the time budget. Synthetic clients block until data arrives or their next 50 ms send deadline once in play.

Each 16-CPU tier requires at least 19.9 measured TPS, at least 159 intervals and zero start gaps of 100 ms or more over each entire eight-second step. At 250 clients it requires three consecutive passing windows. The `window_ticks`, `window_tps`, `window_gap_ms` and `gaps_100ms` fields cover the whole sample. Separate `ramp` events report gaps while joining and streaming, excluding the wait before the first world tick. Any join interval of 100 ms or more also fails that step on 16 CPUs. Pending animation counts must reach at least 90% of client-ticks there. Both events record peak time spent in the world tick, one admission, one batch of socket pumps, a streaming pass and a sleep or yield. These wall times include any scheduling delays. The setup, simulation and sync peaks describe the same slowest world tick in the interval. An independent thread on the same server CPUs sleeps for 5 ms at a time. `peak_wake_ms` is its largest excess sleep time observed during that interval. A late wake can overlap other work and does not identify the cause of an individual stall. Nothing is subtracted from the tick times or pass criteria. For the first 32 gaps of at least 100 ms per window, `STALL` logs also show the world thread's CPU time and run queue wait between tick starts from Linux schedstat, when available. The kernel can disable wait accounting, and guest counters cannot identify every host pause. When a tick interrupts the socket sweep, the fixture makes a bounded nonblocking write pass for queues at least one-third full before processing more input. These writes count toward the I/O peak. The fixture starts flushing each new peer as part of admission. Before a tick it also retries sockets whose queues occupy the next broadcast reserve, counting that time in the gap between tick starts. The native Play loop allows one additional bounded write turn when a progressing socket still occupies that reserve. The `peak_input_ms`, `peak_output_ms` and `peak_drain_ms` counters split out the longest individual read and dispatch, regular socket flush and pre- or post-tick drain pass.

Up to ten disjoint views can use the bounded terrain queues when all lighting borders and the 75-chunk reserve fit. With more views than workers, whole views share queues in round-robin order. Eight views on six workers therefore need no extra threads. The server checks its streaming budget between clients and resumes with the next client after yielding.

Measurement waits until every client has received all 289 expected chunks, acknowledged the view and entered Play. The server resets counters, then runs eight seconds of movement. Tick percentiles and average tick time use the latest 100 completed world ticks and nearest ranks. The setup, simulation and synchronization averages use the entire eight-second measurement window. The test separately times event processing, entity updates, sounds, player vitals, packet encoding and distribution to viewers inside synchronization. The stage averages are useful for locating work. Their longer window means they can differ from the latest 100 ticks. TPS uses actual start-to-start intervals. Packet handling and socket writes outside the world tick affect process CPU and cadence. The final three seconds determine CPU utilization from the server's user and system CPU time divided by wall time and allocated logical CPUs. Memory comes from Linux VmRSS and proportional PSS where available. Queue and movement counters distinguish a completed sample from a stalled or reduced workload. An incomplete step ends that tier and remains visible in the logs.

## Interpretation

This fixture exercises Ironleaf's real simulation, chunk queues, movement handlers and protocol encoders. Its offline login transport, in-memory world and test-only client limit differ from a public Railway game. Regions use server teleports. The measurement warms terrain in memory before each steady sample. Pumpkin's published setup uses pre-generated disk terrain and a Ryzen 9 9950X. These differences and the servers' different levels of feature coverage prevent a head-to-head performance claim. A valid ranking would require both servers on the same host, the same gameplay workload and a common external observer.

## Phase 7 measurements

The target is a complete unexplored view in under 1,000 ms. Check both the 625th packet entering the server queue and the last acknowledgement arriving over TCP. Generation, network delivery and drawing on a player's screen have different costs.

[Download the measurements as JSON Lines](server-benchmarks-20261220.jsonl). Each line records a run, a revision and one event. The four values in a queue event are elapsed milliseconds at chunks 1, 9, 201 and 625. A `timeline` event records the corresponding queue trial's first and last observed installation times, polls, waits and tick durations, with prepared frame hits and byte counts where available. Terrain workers run during waits. Time spent preparing frames can overlap polling.

The `rotation` run includes one-based execution order and has no separate timelines. The `movement` and `startup` runs each contain two builds on one runner. A `capacity` event summarizes the server's startup messages for one CPU budget. `processes` counts how many times that exact configuration appeared. Older revisions did not report frame workers. The `epyc-9v45` and [`epyc-7763`](https://github.com/Smith2912/Ironleaf/actions/runs/50616472744/job/156184418068) runs provide additional hardware samples. The `railway` run includes the backlog logged at each aborted step.

All clients are synthetic. The data covers 44 queue trials, 35 TCP trials, 74 completed load steps and three aborted joins. Across the 74 completed steps, actual cadence ranged from 19.982 to 20.015 TPS. Every step accepted at least 19.638 moves and 19.638 swings per client per second on average and recorded zero new position corrections. These ranges exclude joins that stopped before measurement. The archive omits infrastructure identifiers and error text.

### Same-host comparison

[Three builds on one four-vCPU Xeon 6973P-C runner](https://github.com/Smith2912/Ironleaf/actions/runs/50615352510/job/156180869084) used the same Rust 1.99 release flags and seed-0 teleport to chunk (412, −300). Each build ran in a fresh process three times, rotating the order. All nine trials generated 729 chunks, including the entire lighting border. Timings include simulation, lighting, edit replay and compression through 625 visible chunks queued with immediate synthetic feedback. They exclude startup, TCP delivery and client rendering.

| Revision on that runner | First | Ninth | 201st | 625th | All three completion times |
| --- | ---: | ---: | ---: | ---: | --- |
| 74e2163 baseline | 290 ms | 435 ms | 1,984 ms | 5,348 ms | 5,191 / 5,408 / 5,348 ms |
| 8e5b7f6 Railway benchmark revision | 72 ms | 113 ms | 488 ms | 1,185 ms | 1,192 / 1,185 / 1,136 ms |
| f6fd32b before movement batching | 67 ms | 106 ms | 455 ms | 1,041 ms | 1,048 / 948 / 1,041 ms |

Columns show median milestones. In this comparison f6fd32b took 80.5% less time than 74e2163 and 12.2% less than 8e5b7f6. The [original 5,208 ms observation](https://github.com/Smith2912/Ironleaf/actions/runs/50561200036/job/156012013869) used a different host. Run-to-run and host variability matter. One subsecond trial does not establish a repeatable subsecond result.

### Five full views on four vCPUs

[Revision 97e1b26](https://github.com/Smith2912/Ironleaf/actions/runs/50619047594/job/156192281483) ran on AMD EPYC 9V74 with four logical CPUs and a 13 GiB memory limit. Each row pairs two separate fresh processes. Each process generated exactly 729 new chunks and completed all lighting work. The TCP client checked every position in the visible 25×25 square. All five TCP trials recorded zero corrections.

| Trial | First queued (ms) | Ninth | 201st | 625th | TCP ACK (ms) | Server RSS at ACK (MiB) |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| 1 | 69.2 | 109.7 | 471.1 | 1019.3 | 1072.0 | 403.5 |
| 2 | 69.7 | 111.5 | 488.0 | 1025.5 | 1086.7 | 414.9 |
| 3 | 68.1 | 104.5 | 463.4 | 1170.3 | 1064.1 | 408.4 |
| 4 | 67.7 | 104.8 | 451.4 | 1035.9 | 1094.3 | 411.8 |
| 5 | 73.2 | 113.1 | 477.7 | 1043.5 | 1097.9 | 411.8 |
| Median | 69.2 | 109.7 | 471.1 | 1035.9 | 1086.7 | 411.8 |

Every queue and TCP trial on this runner exceeded one second. Median readiness was 1237.3 ms including initial terrain generation. In-memory shutdown took 10.8 ms. The [earlier 8fd62be tests](https://github.com/Smith2912/Ironleaf/actions/runs/50611907450/job/156170024695) on four EPYC 9V45 vCPUs measured medians of 772 ms queued and 803 ms acknowledged, with all five of each under one second. The EPYC 7763 run on c5ee886 measured 1,253 ms queued and 1,285 ms acknowledged. Both the hardware and revision vary across these samples.

### Moving clients on two server vCPUs

The 97e1b26 image on the EPYC 9V74 used two logical CPUs for Ironleaf and two for the clients. All completed steps recorded zero new chunks and zero position corrections in the measurement window. Times are in ms. The backlog is the largest number of queued frames seen by the socket pump during measurement.

| Regions | Clients | TPS | Mean | p50 | p95 | p99 | CPU | RSS (MiB) | Backlog | Published Pumpkin mean |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 1 | 20 | 20.000 | 1.39 | 1.37 | 1.70 | 1.88 | 4.2% | 282.5 | 95 | — |
| 1 | 50 | 20.001 | 1.89 | 1.86 | 1.96 | 2.62 | 11.2% | 282.5 | 162 | 2.31 |
| 1 | 64 | 20.000 | 2.15 | 2.13 | 2.31 | 2.67 | 14.3% | 282.5 | 185 | — |
| 1 | 100 † | 20.005 | 2.86 | 2.80 | 3.18 | 4.81 | 22.5% | 285.0 | 260 | 3.95 |
| 1 | 150 † | 20.003 | 3.61 | 3.54 | 4.07 | 4.47 | 28.5% | 295.1 | 378 | 7.62 |
| 1 | 200 † | 20.005 | 4.47 | 4.41 | 4.98 | 5.31 | 32.7% | 306.7 | 562 | 12.71 |
| 1 | 250 † | 19.992 | 5.43 | 5.28 | 6.05 | 6.57 | 36.7% | 315.6 | 640 | 8.96 |
| 8 | 20 | 20.002 | 5.11 | 5.04 | 6.04 | 6.23 | 7.8% | 795.7 | 77 | — |
| 8 | 50 | 19.998 | 6.38 | 6.26 | 7.60 | 7.93 | 15.2% | 800.5 | 152 | — |
| 8 | 64 | 19.999 | 7.12 | 7.11 | 8.39 | 8.78 | 18.3% | 803.1 | 188 | — |

† Stress fixture only. The game server still admits at most 64 players. The eight-region check stops at 64 on this host. The shared run ends at 250 by design. [Pumpkin's published Tier 1 means](https://docs.pumpkinmc.org/about/benchmarks) use 0.2.1+26.3 at bc494ec66 on a Ryzen 9 9950X. The last column provides context only. Hardware, persistence, crowd rules, supported mechanics and the method of computing TPS differ. Their table has no corresponding 625-chunk cold-view measurement.

### Effect of grouping player movement

In the same job the runner tested 97e1b26 first, then c5ee886. The new build groups movement by dimension, tracks queue bytes and caches the bounds of a fully delivered view. With the other configuration held constant, the two builds produced these single-region timings. The distribution columns measure only copying encoded updates to each connection. Each build ran once at each population, so small differences may be noise.

| Clients | Previous mean (ms) | New mean | Previous p99 | New p99 | Previous distribution (ms) | New distribution |
| ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| 50 | 2.13 | 1.89 | 2.86 | 2.62 | 0.112 | 0.008 |
| 64 | 2.00 | 2.15 | 2.85 | 2.67 | 0.152 | 0.012 |
| 100 | 2.95 | 2.86 | 3.85 | 4.81 | 0.324 | 0.026 |
| 150 | 4.85 | 3.61 | 6.34 | 4.47 | 0.890 | 0.055 |
| 200 | 6.93 | 4.47 | 8.60 | 5.31 | 1.924 | 0.109 |
| 250 | 10.30 | 5.43 | 11.19 | 6.57 | 3.634 | 0.136 |

At 250 clients, distribution time fell 96.3% and mean tick time fell 47.3%. The server accepted 40,014 moves and 40,014 swings in 8.01 seconds. At 64 clients in one region, mean tick time rose by 0.15 ms and p99 fell by 0.18 ms. At 100 clients p99 rose by 0.97 ms. With 64 clients spread across eight regions, the mean fell from 7.91 to 7.12 ms and p99 fell from 9.98 to 8.78 ms. The two builds had similar median times to queue and acknowledge 625 new chunks.

### Generating and installing terrain

The [97e1b26 terrain tests](https://github.com/Smith2912/Ironleaf/actions/runs/50619047594/job/156192281451) ran on a four-vCPU Xeon 6975P-C. A new generator visited the same 625 destinations in row order, including the terrain that decoration needs from neighboring chunks. The sequential run took 1,641 ms. With one helper it took 886 ms. Both timings include computing the fingerprint of the generated blocks, biomes and fluid updates. Both matched the expected value (`e84c3de1af08e007`). This test ends before live installation, lighting and network encoding.

A different test on that runner installed all 729 chunks in 932 ms with two workers. Forcing ten workers on the same four CPUs took 1,071 ms. The installed blocks and biomes produced the same fingerprint in both runs (`2ccc4653b6185a9d`). For the ten-worker run, all 729 light results matched the reference after replaying the installation order. The ten-worker run exercises correctness under contention. It cannot estimate performance on a 24-vCPU machine.

### Movement and cached terrain

A [separate release test](https://github.com/Smith2912/Ironleaf/actions/runs/50619047594/job/156192281207) used four Xeon 6975P-C vCPUs. These tests use the in-process harness with release LTO disabled and 16 code generation units. They check different conditions from the Docker runs.

* Two players sprinted across eight chunk borders each in 33 seconds. The server recorded 20.03 TPS, 2.36 ms p99 and no position corrections. No streaming poll took 50 ms or more.
* A fresh teleport queued all 625 chunks in 981 ms with immediate feedback. This is one observation on this host.
* Preparing the login view while idle took 1,218 ms. The checkpoint matched before and after preparation, including a cow in the test world. The test then changed a block and checked that the outgoing frame changed. With this cached view and a 75 ms delay for each acknowledgement, the server queued the full view in 2,971 ms with one outstanding batch and 764 ms with up to four.

### Stronghold searches and startup

The [two builds on one runner](https://github.com/Smith2912/Ironleaf/actions/runs/50621811339/job/156201027393) used four Intel Xeon 6975P-C vCPUs. The runner tested da03b55 first and 97e1b26 second. Both started from the same empty seed-42 world, generated initial terrain, opened the listener and accepted a TCP connection. Times are in ms. Boot, shutdown and resident memory are medians of three new processes. The two fresh-view columns report medians of five other processes per path using seed 0.

| Build | All boots | Boot | Stop | RSS at readiness (MiB) | 625 queued | TCP ACK |
| --- | --- | ---: | ---: | ---: | ---: | ---: |
| 97e1b26 | 1,236.6 / 1,281.2 / 1,228.6 | 1,236.6 | 8.7 | 118.8 | 958.9 | 998.8 |
| da03b55 | 639.7 / 631.8 / 632.3 | 632.3 | 5.6 | 117.5 | 958.3 | 984.6 |

Median time to readiness fell by 48.9%. The new build completed four of five queue trials and four of five TCP trials in under one second on this runner. All views generated 729 chunks and all TCP trials checked 625 positions with zero corrections. The five TCP completion times for da03b55 were 984.6, 985.3, 981.2, 1,003.1 and 968.1 ms. Both builds had similar queue and delivery times. The reduction in readiness time comes before the teleport.

In the five da03b55 queue trials, the median time to observe the first terrain installation was 42.6 ms. The last installation appeared at a median of 943.4 ms. The remaining time to queue all 625 chunks ranged from 13.8 to 15.0 ms. Each trial queued 3,691,358 compressed bytes. Terrain generation, lighting and compression overlap, so these observations cannot isolate the CPU cost of any one stage.

For the movement tests on this host, two logical CPUs ran the server and two ran the clients. With 64 clients in one region, da03b55 held 20.003 TPS with a 1.24 ms mean tick and a 1.28 ms p99. Across eight regions the same client count held 20.000 TPS with a 4.42 ms mean and a 5.68 ms p99. The synthetic 250-client test in one region recorded 20.000 TPS, a 3.39 ms mean and a 3.88 ms p99. All three steps recorded zero corrections.

The [stronghold tests](https://github.com/Smith2912/Ironleaf/actions/runs/50621811339/job/156201027399) on AMD EPYC 7763 compared all 128 positions and the final biome lookup with sequential generation for each seed. At startup the server now checks which previous biome can win a tie at each site. It computes exact positions only for sites that can affect a requested chunk or be the closest match. Each result is shared across generator threads. A caller requesting the entire list still resolves all sites.

For seed 42, startup work on strongholds fell from 895.6 to 1.37 ms. The first eye lookup from the origin took 9.69 ms. For seed -901, startup work on strongholds fell from 849.4 to 0.99 ms. The first eye lookup from the origin took 11.32 ms. Each of these lookups resolved one site. Other positions can require more searches.

[Pumpkin reports](https://docs.pumpkinmc.org/about/benchmarks) 9.6–12.9 ms to start, 41–71 ms to stop and 60 MiB idle. Its test uses pre-generated terrain and different CPU allocations. Ironleaf still spends time generating the spawn area, and the test server exits without writing a save. These measurements cannot establish which server starts or shuts down faster under identical conditions.

### Fresh view on the startup revision

The [da03b55 streaming run](https://github.com/Smith2912/Ironleaf/actions/runs/50621811339/job/156201027348) on four AMD EPYC 9V45 vCPUs started with an empty destination. It queued the first chunk at 50.8 ms, nine at 79.0 ms, 201 at 345.5 ms and the full 625 at 742.6 ms. It installed 729 new chunks and queued 3,691,358 compressed bytes with immediate feedback. A separate 33-second sprint with two players recorded 20.03 TPS, a 2.86 ms p99 tick and zero position corrections.

This single run uses the in-process harness. The [da03b55 terrain job](https://github.com/Smith2912/Ironleaf/actions/runs/50621811339/job/156201027399) on four EPYC 7763 vCPUs took 1,120 ms just to generate the 625 destinations in row order with one helper and verify the fingerprint. Use the repeated socket trials for end-to-end delivery on the test machine.

### Railway with 24 vCPUs and 24 GB

The isolated [8e5b7f6 build](https://github.com/Smith2912/Ironleaf/commit/8e5b7f6416524da32e9424f7779795dfd4c9572e) detected the 24-vCPU budget on an AMD EPYC 9655P and a 24,000,000,000-byte memory limit. All 13 full-budget processes selected the same limits of ten Overworld terrain workers and 4,096 resident chunks per dimension. Each worker can start a helper. When the driver restricted server affinity to 2, 8 and 16 vCPUs, Ironleaf selected 2, 3 and 6 terrain workers respectively. The memory ceiling stayed the same. These are startup limits. Actual allocation follows demand.

This run predates background frame encoding, further terrain and lighting optimizations, movement grouping and on-demand stronghold searches. The [current policy](MULTIPLAYER_PLAY.md) also allows two background frame encoders with the 24-vCPU budget. The automated tests exercise that policy. Only 8e5b7f6 ran on Railway for this comparison.

| Five independent trials per path (ms) | Best | Median | Worst | Under 1,000 ms |
| --- | ---: | ---: | ---: | ---: |
| 625 queued | 1,304.7 | 1,374.9 | 3,027.5 | 0 of 5 |
| 625 acknowledged over loopback | 956.7 | 1,248.7 | 1,633.1 | 1 of 5 |

All five TCP clients checked all 625 positions with zero corrections. Server RSS at the final acknowledgement ranged from 1,026 to 1,045 MiB. Three fresh boots took a median 985.6 ms to readiness. Shutdown took a median 11.6 ms.

| Server vCPUs | Regions | 64 clients mean tick (ms) | 64 clients p99 (ms) | Highest completed step | Next step stopped during join |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 2 | 1 | 7.61 | 38.00 | 100 | 150 |
| 8 | 1 | 5.11 | 9.67 | 150 | 200 |
| 16 | 8 | 15.50 | 24.71 | 150 | 200 |

The earlier test fixture measured backlogs of 1,037, 1,043 and 1,142 frames respectively, beyond the 1,024-frame limit. The newer fixture counts the initial roster separately during synthetic joins above 64 clients. It also accepts logins on a separate thread. The later four-vCPU runs cannot establish a new capacity for Railway. The disposable service used no public endpoint or game volume and was removed after testing. These are in-memory results. They exclude real network latency and production save I/O.
