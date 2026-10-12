# Static container recipe audit

This tool reads Dockerfile text and a review policy. It never invokes Cargo,
Docker, a server, sockets, authentication, native code or Railway. Python 3.11+
and its standard library are the only requirements. Synthetic tests are
authorized by the supporting workstream assignment; they do not recreate the
blocked runtime qualification task.

```sh
python3 tools/container-audit/audit.py path/to/Dockerfile path/to/policy.json --context .
python3 -m unittest discover -s tools/container-audit -p test_audit.py -v
```

Exit 0 means the supported static declarations match; exit 1 means refusal or a
mismatch. Output always states that PASS is not provenance clearance,
authentication/cleanup qualification, deployment approval or playable readiness.
Without `--context`, file hashes and the actual production manifest are unchecked.

## Owner policy

`fixtures/policy.synthetic.json` documents the schema. Its digests, review receipt,
images, package and source are invented test inputs, not deployment inputs. The
synthetic Dockerfile is never built and is not a template for a playable server.
Replace the policy with an independently reviewed receipt for the owner's exact
immutable production graph. This tool does not issue that receipt.

- `production`: explicit manifest path, package, binary, ordered feature list and
  exact exec-form start arguments. Known M80 slice/status/dummy executables are
  refused as production targets.
- `graph`: origin declaration `original-ironleaf`, human/owner review receipt and
  exact relative input paths with SHA-256 hashes. Include all referenced
  manifests, the authoritative lock, binary source, source/build/configuration
  files and applicable notices. Directory, glob, traversal and whole-context
  declarations are refused. With `--context`, declared paths must be files inside
  the context, hashes must match, and the named manifest/binary source must agree.
- `copies`: the complete ordered COPY sequence, each with `from` (`context` or a
  prior named builder stage), literal `sources` and `destination`. Context sources
  must occur in the hashed graph. Explicit file copies should preserve the source
  directory layout required by Cargo. Builder output sources must be individually
  reviewed; their contents are not available in this static check. The production
  artifact must follow Cargo's conventional `target/[TARGET/]release/BIN` layout
  and be copied to the declared startup location in the final stage. Custom target
  directories need an explicitly reviewed dialect extension.
- `reviewed_runs`: the complete ordered literal RUN command sequence, reviewed
  externally before policy acceptance. The one supported production build is
  `cargo build --release --locked --manifest-path MANIFEST -p PACKAGE --bin BIN -j 2`.
  Nonempty features append `--no-default-features --features feature1,feature2`.
  Enabled native support appends `--target x86_64-unknown-linux-gnu`. Other commands
  must exactly match this allowlist; their behavior is not interpreted or executed.
- `native`: explicit `enabled` boolean. When true, also declare OpenSSL `version`
  `3.5.9`, qualified input `sha256`, `target` `x86_64-unknown-linux-gnu`, a
  `review_receipt` and individually copied `runtime_files`. The digest is a
  required declaration, not an acquisition or verification receipt. Independently
  establish the absolute `IRONLEAF_OPENSSL_359_PREFIX`, appropriate loader paths,
  provider files and any openssl-sys build environment in reviewed build commands.
  This tool does not prove a header/library match, symbol availability, provider
  behavior, resolver containment or worker cleanup.

The accepted dialect uses digest-pinned named FROM stages, JSON-array COPY,
literal RUN and one final exec-form CMD or ENTRYPOINT. WORKDIR, USER, ENV, LABEL,
EXPOSE and STOPSIGNAL are permitted but not semantically validated. Unsupported
syntax, ARG, ADD, external COPY stages, heredocs and ambiguous startup composition
are refused. Extend the dialect only with an explicit review and fixtures. This
intentional restriction may reject an otherwise valid Dockerfile.

## Remaining manual review gates

The file/hash allowlist is a declared graph inventory, not a dependency resolver.
Verify that it is complete against manifests, locks, workspace members, path and
registry dependencies, build scripts, generated inputs and every reviewed RUN
command. Confirm target/toolchain/base-image compatibility and private artifact
handling. Validate COPY destinations, executable permissions, runtime shared
library closure, startup arguments, persistence ownership, port configuration and
signal/shutdown behavior in separately authorized work.

The Pumpkin/archive/JAR name check is only a known-input tripwire. Renamed code,
inherited implementations hidden in reviewed files, downloads or unreviewed
transitive dependencies cannot be ruled out by text matching. An allowlisted RUN
could still fetch arbitrary material or build additional targets. Policy receipts
and digests can be fabricated; external review is required. A Docker build success
would still not establish authentication, gameplay or runtime qualification.

At M80, root Cargo owns ten internal crates; candidate authentication packages
under scratch are separate workspaces. Root `--workspace` does not integrate them.
Neither `ironleaf-host` nor `ironleaf-status-host` is a gameplay server. The owner
must provide the production package, its real graph and launch contract before
this check can assess the intended recipe.
