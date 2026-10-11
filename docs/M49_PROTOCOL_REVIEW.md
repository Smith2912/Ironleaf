# M49 protocol-team source review

The complete changed delivery owner and scheduler were read, including the
bounded all-row progress scan, private generation custody, caller receipt-capacity
preflight, and common legacy-discard engine. The eight complete new prospective
bodies and all their helpers were authored and read. The affected existing eight
delivery, two typed-chunk delivery and eight scheduler bodies/helpers were also
reread; their original custody, fault and fairness contracts remain intact.

No required source correction was found in this review. Completion capacity is
checked before zero-resource return and before all callbacks; only admitted
cursor-order owners contribute. Whole acknowledgements produce one leading
completion each. Partial acknowledgement and fault cleanup remain distinct;
prior successful completions survive later faults. Unwritten caller tails are
unchanged. The initial sum is bounded by 64 times 16 frames and no frame can be
admitted through an exclusive safe owner borrow during the sweep.

The eight new bodies cover foreign generation and nonfront progress; unchanged
zero-work refusal; partial then once-only completion; later fault; partial visit
capacity at a rotated cursor; FIFO across owners; invalid-write/closed cleanup;
and legacy sweep discard. Parent promotion uses
`crates/ironleaf-java/tests/delivery_receipts.rs`.

This is source-reviewed reasoning, not runtime evidence or proof of remote
delivery. A private process-local generation is neither identity nor authority;
caller-constructible receipts are assertions. Callback behavior and allocator
overhead remain outside logical work and retained-capacity policies. Parent owns
compiler evidence; this worker executed no fixtures, callbacks or compiler.
