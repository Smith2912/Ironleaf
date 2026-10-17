# Protected M90 package source

This directory prepares source and build artifacts only. It does not authorize or
execute the controller, a container, the guarded host, a listener or a client.
The product code remains pinned to M90 commit
`7af0a06c48bea2d45f46c413cf7577c1d183f882` and manifest
`fc5152cf15b5f27496c8bc27b77351758046b835c301d78f2929d2900be3bb1d`.

`prepare-context.py` requires a clean exact package commit, the already qualified
and verified OpenSSL 3.5.9 native input and a complete notice bundle
bound to the exact `Cargo.lock`. It performs only Cargo compilation/linking and ELF
metadata inspection. It produces ignored `build-input` and `artifacts` directories:
the protected-RPATH host and inner supervisor enter the image context; the outer
controller remains a host artifact. It never invokes Docker.

`assemble-notices.py` builds the committed `third_party/locked-notices` seal from
Cargo.lock checksum-verified `.crate` archives. It reads metadata and notice bytes
directly from strict regular tar members. Four package archives that omit their
workspace license files use official Git repositories at the exact commits recorded
inside those archives, with Git replacement objects disabled. `assemble-native.py`
creates an ignored, symlink-free native stage from the previously qualified
libcrypto identity, exact 142-header manifest and OpenSSL license. It creates the
fixed empty config, module, engine and certificate paths required by M90. Both
assemblers normalize directory/file modes to 0755/0644.

The protected Dockerfile contains no `RUN` instruction. It copies the compiled
artifacts and exact native/legal inputs onto pinned Rust/debian image contents,
sets five immutable identity labels, including the package-provenance SHA-256,
retains a numeric nonroot user, and directly
executes the Rust inner supervisor. The recorded build command uses network-none,
no pull and no cache. Building still requires both pinned base images to be already
present. `finalize-image.py` performs read-only image metadata inspection and writes
an exact image provenance record; it never creates or starts a container.
The build/finalize scripts default to `/usr/bin/docker` but accept an explicit
regular, non-group/world-writable `--docker` path for the build executor. Record its
exact path, SHA-256 and client/daemon versions in build evidence. This build-only
choice does not change the controller's fixed `/usr/bin/docker` runtime contract.

The outer controller is deliberately limited to one network-none fresh-world
qualification attempt. A small front end starts the fixed installed controller
under `/usr/bin/setsid`; that independent session is the watchdog and retains
capacity/container custody if the front end dies. Before create it verifies the
image ID, entrypoint, command, environment, user, workdir and five labels. It then:

1. atomically creates the sole capacity slot;
2. starts the 45-second outer window before `docker create`;
3. creates with 512 MiB memory and swap ceiling, 32 PIDs, one CPU, no capabilities,
   no-new-privileges, private IPC/cgroup namespaces, read-only root, no persistent
   log driver, `nofile=128`,
   `core=0`, 8 MiB shm, 16 MiB `/tmp` and 64 MiB disposable world tmpfs;
4. verifies the stopped container's exact effective configuration and labels;
5. copies and hashes both stopped-container binaries before start;
6. owns `docker start --attach` until exit or the absolute trigger;
7. kills if still running, waits, removes the container and anonymous volumes, and
   proves absence by both filtered listing and failed exact-ID inspection;
8. writes a nonsecret cleanup receipt and only then removes the capacity slot using
   a fixed release-pending tombstone that also blocks acquisition.

Every Docker CLI call has a five-second bound and 64 KiB output cap. Cleanup has a
separate 15-second bound. Create-response loss, unknown ID, daemon ambiguity,
unexpected configuration, failed kill/wait/remove/absence, receipt failure or slot
removal failure retains the slot as quarantine. There is no stale-slot adoption,
automatic recovery or numeric-ID discovery. The controller records no membership
UUID. Its local binary-extraction cap is 128 MiB per file.

The eventual host must provision, without this program changing host security:

- the reviewed controller at `/usr/local/bin/ironleaf-playtest-controller`, owned
  by root and not group/world writable;
- root-owned nonwritable `/usr/bin/docker`, `/usr/bin/sha256sum` and `/usr/bin/setsid`;
- a dedicated nonroot controller identity with access to the exact Docker socket;
- a service-manager exec boundary that starts the initial controller with a clean,
  explicitly allowlisted environment and no loader or proxy variables; the
  controller's own checks occur after its dynamic loader and cannot establish this;
- a controller service cgroup capped at 256 MiB, 64 PIDs and one CPU, with
  `nofile` soft/hard at most 128, core soft/hard zero, no effective/permitted/
  inherited/ambient capabilities and no-new-privileges;
- empty mode-0700 `/var/empty/ironleaf-docker-config` owned by that identity;
- mode-0700 `/var/lib/ironleaf-controller` and its `receipts` child owned by it;
- a Docker daemon with cgroup-v2, private cgroup namespaces, read-only roots,
  tmpfs option enforcement and the reviewed default seccomp profile;
- no service manager kill mode that terminates the detached watchdog session when
  the front end exits.

Those properties are runtime prerequisites, not established by compilation. The
controller currently creates `--network none` and no port mapping, so it cannot be
used for a user client playtest. A later reviewed source change must add an exact
loopback-only route after this package passes its closed failure matrix.
