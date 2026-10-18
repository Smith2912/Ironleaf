A real client now reaches loaded/ready/Play, then disconnects on the diagnostic
16-envelope limit. Add a separate fixed Railway60 profile so ordinary movement
and tick notifications can continue for up to60s after readiness, within a78s
predeclared whole lifetime and coordinated finite quotas. Diagnostic defaults,
online authentication, UUID restriction, fixed buffers and worker CPU/memory/FD
limits remain intact.

Independent native update/byte limits, all-frame rate accounting, precommit output
headroom and probe/input epoch checks keep increased allowances bounded. The
original real60s driver qualification and separate retained native cipher workload
passed under the unchanged process limits. Evidence and remaining live-client
limitations are in RAILWAY_60S_PROFILE.md, RAILWAY_60S_RESULTS.json and RAILWAY_60S_REVIEW.md. No merge or
deployment is included.
