# Predicted actions and unsequenced controls

The real terminal trace identifies packet41 (`0x29`) and an11-byte payload. It
does not disclose the PlayerAction substatus or sequence. The original fixture
therefore reproduces a confirmed custody defect consistent with that framing;
it does not assert that the user performed this exact action.

Pinned client metadata inspection established that the three-argument
PlayerAction constructor supplies sequence0, while predicted action requests can
carry increasing positive sequences. These are separate custody domains.

Before repair, the actual bounded scripted connection accepts START0/sequence1,
then closes on an ordinary ABORT2/sequence0 with
`Bootstrap(Gameplay(Sequence(StaleSequence)))`. The failing regression and log are
`positive_start_then_unsequenced_abort_regression` and
`/workspace/action-custody-before.log`. The ABORT body is exactly11 bytes.

The new original `action_custody_tests.rs` module reuses the reviewed Railway60
configuration/bootstrap/loading/teleport fixture. It uses no socket, account,
authentication receipt, native execution or game/reference execution.

The tests require:

- Zero-sequence direction/abort/drop/release/swap/stab controls preserve the
  pending positive receipt and cannot reset or advance prediction custody.
- Direction preserves a matching break attempt; abort cancels it. Neither
  control mutates the world or inventory. Unsupported item operations return
  authoritative inventory correction without implementing item/entity behavior.
- Fresh predicted actions still work; stale or zero START/STOP after a positive
  watermark still close explicitly. No high-water reset is permitted.
- An out-of-bounds movement first receives the existing authoritative correction.
  Its matching acknowledgement completes before ordinary movement and digging.
- Every split of the13-byte control frame and byte-fragmented STOP preserve the
  same final model. Malformed, noncanonical, negative and trailing bodies close
  without partial world, inventory or receipt effects.

The existing controlled-chunk scope, online authentication, ground-only movement,
authority checks, deadlines and quotas remain prerequisites. Scripted success is
not actual-client acceptance; a later real-client attempt remains necessary.
