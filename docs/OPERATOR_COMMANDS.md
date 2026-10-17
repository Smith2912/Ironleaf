# Original bounded operator command grammar

The ironleaf-host parser accepts an in-memory ASCII byte slice and returns a
bounded vector of original operator commands. It performs no file access, loading,
editing, checkpointing or lifecycle transitions. This grammar is not a Minecraft
command language, protocol, Java schema or persistence-format compatibility claim.

## Exact syntax

Each LF-separated line contains one command. Tokens are separated by ASCII space
or tab, including optional leading/trailing space or tabs. One terminal CR may be
present on a raw line, supporting CRLF input; it is stripped before tokenization.
The final line may also end in CR without LF. Any other ASCII control byte, including
an interior CR, NUL, form feed, vertical tab or DEL, is InvalidCommand. Non-ASCII
bytes are NonAscii. Keywords and policies are case sensitive. Blank lines (after
the same validation) are ignored. There are no comments, aliases or path tokens.

| Command | Arguments and effect represented |
| --- | --- |
| `status` | Read-only lifecycle status request |
| `create x z default` | Chunk coordinates and opaque default state |
| `load x z` | Existing chunk coordinates |
| `edit x y z expected replacement` | Block coordinates and opaque comparison/replacement states |
| `checkpoint` | Explicit checkpoint request |
| `unload clean` | RequireClean unload policy |
| `unload discard` | Explicit DiscardDirty unload policy |

There is no finish command. Lifecycle finish is a separate ownership API operation.
Exact token arity is checked before numeric conversion. Chunk/block coordinates
are signed i32: an optional single minus followed by one or more ASCII decimal
digits. A plus sign is rejected. State values are u32 with decimal digits only;
minus and plus signs are rejected. Leading zeros and signed negative zero are
accepted. Overflow or any other numeric syntax is InvalidInteger. An unknown
keyword, extra/missing argument or unknown unload policy is InvalidCommand.

## Limits, failure and allocation

CommandLimits independently bounds the entire input's bytes, each raw line's bytes,
and the number of nonblank commands. InputLimit is checked first. The raw line cap
includes terminal CR but excludes the LF delimiter. Blank lines still consume
input/line budgets. Error line numbers are one-based and include blank lines.
Each line checks its length, ASCII encoding, controls, syntax and integers in that
order. A validated command beyond maximum_commands returns CommandLimit. Processing
stops at the first error; later input need not be inspected after rejection.

The first pass validates/counts the batch without heap allocation, using a fixed
six-token array per line. Only after every line passes does the parser fallibly
reserve the actual command count with try_reserve_exact; allocation failure is
AllocationCapacity. A second deterministic pass over the same borrowed immutable
input emits commands into the reserved vector. It never reserves the configured
maximum when fewer commands are present. Empty/blank input returns an empty vector
without allocating. The returned vector is private until complete, and malformed
input cannot emit a partial batch or mutate any host state. These are parser-level
guarantees; execution of an accepted batch has the runner's separate sequential
failure and ownership contract, not transactional rollback of earlier operations.

Byte/line/command bounds constrain per-call storage and traversal. They provide
no aggregate CPU quota or timeout across repeated caller operations. No unbounded
token collections, decoded strings, path construction or text normalization occurs.

## Evidence and provenance

World team authored parser.rs and this document from the owner's frozen original
M8 contract; lead owns shared types, parser fixtures and compilation, and simulation
owns the runner and independent runner fixtures. This team performs read-only
cross-reviews and no compiler, test, runtime, filesystem-fixture execution, install
or deployment. Compile/source review evidence cannot establish runtime behavior.
No external implementation, game archive or extracted data was consulted/imported.
New source/docs are GPL-3.0-only; prior exposure remains in PROVENANCE.md and no legal
clean-room claim is made.
