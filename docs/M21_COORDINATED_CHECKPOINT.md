# M21 coordinated original persistence

A private prepared token captures the process-local WorldSession identity, exact
sorted resident set (at most two chunks), each chunk token, and the actor owner
token. Commit checks those identities and current versions and reserves its
bounded result vector before the first I/O. This is logical preflight; host byte
caps, existing file validation, encoding allocations and I/O may still fail for
an individual record. The original actor format and chunk format are unrelated
to Minecraft saves and carry no network authentication authority.

Writes occur in sorted chunk order followed by one actor record. Each gets a
Committed, Failed or NotAttempted status. The first returned failure stops later
writes. A committed-owner rejection includes its already-visible replacement
receipt. A rename error may have unknown visibility, so absent receipts never
prove that nothing was written. No automatic rollback, retry, repair, record
deletion or temporary-file deletion occurs. Actual files and generations must
be inspected before deliberate recovery and a newly prepared retry.

Each acknowledged replacement advances that owner's generation. Directory
uncertainty keeps the owner dirty. All per-record directory acknowledgements
still do not establish cross-record atomicity or crash consistency. A crash or
partial commit may leave records from different logical snapshots; there is no
journal, manifest transaction or automatic reconciliation in this milestone.

Restoring validated actor bytes creates fresh process-local handles and restores
no bindings or permissions. The stored inventory/item integers are original
opaque identities, without Java registry semantics. Resident world owners still
follow their explicit load/unload contract. Pending generation jobs must first
be cancelled through their existing ownership API before a mutable session can
be passed to this coordinator.

Four prospective fixture bodies cover ordered receipts/restored handle rejection,
stale-token preflight, a second-world temporary blocking later records, and a
corrupt actor record after earlier visible world commits. They are source/link
evidence only; no filesystem scenario or test executable was run. No Java 26.3,
Bedrock, durability or crash-behavior compatibility is established.
