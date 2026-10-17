# M91 protected package and outer-controller source handoff

Base product is exact M90 commit
`7af0a06c48bea2d45f46c413cf7577c1d183f882`, tree
`bcd45b5a4bf15425b32428c50f6c8b4720249009`. M90's guarded host and inner
supervisor behavior is unchanged. This milestone adds package/controller source,
build provenance and an execution plan; it does not grant startup authority.

## Completed source boundary

- Protected-RPATH build-context assembly uses a fixed allowlisted Rust 1.99 build
  environment, is locked/offline, jobs two, clean-pin checked and compiles against
  the same exact native tree copied into the image.
- The protected image definition has no `RUN`, uses pinned base image digests,
  copies only reviewed inputs, labels package/product/manifest and exact package-
  provenance identity, runs as
  numeric nonroot and directly enters the M90 Rust supervisor.
- The host controller uses a fixed independently sessioned watchdog, single atomic
  capacity slot, observed 256 MiB/64-PID/one-CPU controller domain, exact
  image/config/binary checks, fixed network-none containment,
  attach ownership, finite command/output/runtime/cleanup bounds and fail-closed
  quarantine. It never discovers a lost create response by name or label.
- Cleanup requires exact-ID running-state inspection, kill if live, wait, forced
  remove, empty exact-ID listing and failed exact-ID inspect before a nonsecret
  receipt authorizes slot removal.
- Build and image provenance scripts distinguish local protected binaries, outer
  controller and final image ID. Image metadata finalization does not create a
  container.

The detailed contract and host prerequisites are in
`deploy/protected/README.md`. The exact unrun matrix is
`docs/M91_CLOSED_STARTUP_FAILURE_PLAN.md`.

## Remaining prerequisite inventory

### Source/build work

1. Supply or regenerate the ignored complete third-party notice bundle bound to the
   final `Cargo.lock`; it is not present in this workspace. Native OpenSSL 3.5.9
   inputs are available and may be staged without native execution.
2. From the final reviewed source commit, run the compile/link context assembler,
   retain protected host/supervisor/controller hashes, build the no-RUN image from
   locally present pinned bases with network none, and finalize its exact image ID.
3. Independently review those exact artifacts and provenance. Compilation or an
   image ID does not qualify loading or startup.
4. Before executing the closed matrix, author, compile, seal and independently
   review the two distinct test-only fault packages specified by the plan. They may
   not be accepted by the production controller or copied into the product image.
5. After the closed matrix passes, add and review a smallest controller source mode
   for a loopback-only client route. The current package hardcodes network none and
   cannot accept a client. Do not pre-enable that route in the qualification image.

### Runtime validation

1. Read-only verify the chosen host's nonroot Docker access, cgroup-v2/private
   namespace enforcement, default seccomp, effective mount behavior, service-manager
   session survival, clean pre-exec loader/proxy environment and exact controller-
   root ownership without changing settings.
2. Execute the separately approved closed matrix at its exact source/image/host/
   daemon pins. Validate loader/native mappings only in cases whose approval names
   them; retain synthetic-only identity and disposable storage.
3. Review every receipt and quarantine. Any ambiguous cleanup leaves runtime
   validation failed and capacity unusable. Prior M89 receipts do not transfer.
4. Qualify the later loopback-only route and same socket/cipher/auth/profile/world
   custody at its exact new pin. No public binding or live account is needed.

### Actual bounded user launch

1. Obtain a fresh explicit user approval naming the exact reviewed loopback package,
   image, controller, host, synthetic/private identity policy and disposable world.
2. Start one instance under the qualified outer controller. Confirm only loopback
   reachability and all fixed resource/deadline/update limits before giving the user
   the connection endpoint.
3. The user performs interactive gameplay. On completion or any stop condition,
   retain outer custody through disconnect, terminal checkpoint, worker/PID1 exit,
   kill/wait/remove, domain absence and receipt review before capacity reuse.

No current source/build result establishes a listener, native/auth execution,
client join, gameplay, durable recovery, public admission, Railway suitability or
broad Java 26.3 readiness. The 10/30/35/45-second and 64-update bounds remain a
diagnostic slice, not a claim of ordinary gameplay lifetime.
