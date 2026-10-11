# Ironleaf original implementation

This branch begins a separately authored Rust server implementation. Java 26.3
behavior is the first target, then Bedrock through a shared simulation, then an
original mod API. This is a library foundation, not a runnable server.
The experimental Java session slice now parses caller-profiled handshake/status
frames and constructs bounded responses without network I/O. Release-target
selection still rejects unsupported profiles.

No release is supported yet. No protocol number for 26.3 is asserted. Compilation
does not establish compatibility, performance, or correctness at runtime.

Read [the architecture and milestone plan](docs/ARCHITECTURE.md),
[provenance](docs/PROVENANCE.md), and [validation](docs/VALIDATION.md).

Compile only with `cargo check --workspace --all-targets --offline -j 2` and
`cargo test --workspace --no-run --offline -j 2`. Never omit `--no-run` under the
current user restriction. No dependencies need downloading.
