The Java26.3 client reaches Play, then disconnects because Player Input0x2b is
unsupported. Verify its pinned one-byte format, validate/discard the advisory
flags, and retain all existing movement authority and session budgets. Malformed
length/reserved-bit payloads fail closed with a static diagnostic category.

The original railway60 regression fails on984ce7b with UnknownPacketId43 after54
controls and now accepts envelope55 plus subsequent supported movement. Tests
cover all256 bytes, frame splits, loading nonprogress, malformed closure and
rate/envelope boundaries.910 workspace tests,39 Railway tests,3 Docker integrity
tests and all-target Railway-feature Clippy pass. Independent review is recorded
in PLAY_PLAYER_INPUT_REVIEW.md. Real-client acceptance after deployment remains
pending; this adds no jumping/sprinting/key-driven gameplay.
