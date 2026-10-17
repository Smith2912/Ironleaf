# M93 closed startup matrix preflight — blocked before execution

The user explicitly approved the M91 17-case closed startup-failure plan after the
M92 protected image was sealed. This preflight performed read-only identity, host
and daemon inspection only. It did not create or run a container and did not invoke
the controller, supervisor or host.

## Exact sealed input

- Source evidence tip: `78372782a9ec99fe80c3f37d2be94c02adfddc06`, tree
  `76efe2d10800bf25c96482ce60683201a2dd1111`.
- Image ID:
  `sha256:638ec8e9d6d108a63c7be3e2066344fb4998d8adf0305d6dcdd4946dcb26acc9`.
- Package provenance SHA-256:
  `e8469ba8c61d2905bd240c366d3dcab1c594373be73c9787c0f4905121b4312b`.
- Image provenance SHA-256:
  `6d03cd1ae766cc2c459cb36c1467dc524db4b67ba6f7924082f0b031c03d3b03`.
- No container carrying `org.ironleaf.owner=ironleaf-guarded-v1` existed at
  preflight.

Read-only image inspection reconfirmed Linux amd64, exact package/product/guard
labels, numeric user `2626:2626`, the fixed supervisor entrypoint, and absent Cmd
and Volumes represented by Docker 28 as JSON `null`.

## Source defect found before execution

The production outer controller expected absent image Cmd as `[]` and applied Go
template `len` to absent Volumes. Docker 28 returns JSON `null`; the image verifier
would therefore reject the exact sealed image before capacity acquisition. The same
unsafe `len` assumption affected absent stopped-container collections.

The scoped correction renders absent/empty security-relevant collections as JSON
and compares every value to its exact expected `null`, `[]` or `{}` representation.
It changes no create argument, identity, capacity, timeout, cleanup, resource,
network, authentication or launch policy. Rust 1.99 locked/offline formatting,
outer-controller check and Clippy with warnings denied pass. The corrected source
must receive independent review and be repackaged before any affected runtime check.

## Host containment blockers

The current executor does not satisfy the reviewed outer-controller prerequisites:

- `/usr/bin/docker` is absent; only the previously reviewed build-only
  `/usr/local/bin/docker` exists.
- `/usr/local/bin/ironleaf-playtest-controller` is absent.
- `/var/empty/ironleaf-docker-config`, `/var/lib/ironleaf-controller`, and its
  `receipts` child are absent.
- The current cgroup exposes `memory.max=17179869184`, `pids.max=max`, and
  `cpu.max=400000 100000`, rather than at most 256 MiB, 64 PIDs and one CPU.
- The current process has `nofile=16384:16384`; its core soft limit is zero but its
  hard limit is unlimited, rather than both limits meeting the controller contract.

The process is nonroot, has zero inherited/permitted/effective/ambient capabilities
and has no-new-privileges set. The Docker daemon reports cgroup v2, cgroupfs,
builtin seccomp and cgroup namespaces. Those passing observations do not compensate
for the failed prerequisites above.

No host path, cgroup, resource limit, credential, Docker daemon setting or security
policy was changed. Installing tools, substituting `/usr/local/bin/docker`, creating
the private roots, weakening the outer checks, or running the controller in another
container would depart from the reviewed plan. The matrix therefore stopped before
case 1. All 17 cases remain UNRUN on M92.
