# Persistence test platform coverage

This package corrects test assumptions over the controlled resource-client yard
in ba5a91d8. It changes test modules and documentation only. Production path,
durability, checkpoint, authentication and writer-fence policies are unchanged.
The delayed-mining candidate338471a4 remains frozen on its separate branch.

## Directory confirmation

The original storage implementation explicitly reports DirectoryUnconfirmed on
non-Unix platforms. A successful file publication/file sync is insufficient to
claim a directory-confirmed checkpoint. The Windows tests must exercise the
resulting refusal and retained custody rather than expect confirmed success.

Five integration checkpoint and five native world-session scenarios require a
real directory-confirmed commit followed by successful load/resume. Their
original Unix bodies and durability assertions remain unchanged, selected with
cfg(unix). Meaningful Windows tests instead exercise actual publication followed
by DirectoryUnconfirmed through those same layers: saved bytes and generation,
edited world, dirty/frozen owner, refused further mutation/checkpoint/finish,
exclusive writer custody and retained reconciliation fence.

Existing portable prewrite/refusal tests remain active, including storage faults,
wrong chunk and reconciliation-fence retention. The existing Windows storage
handle regression remains active: read-only probing observes bytes without
changing them, and strict load reaches the explicit directory-refusal boundary.
This package neither implements nor claims Windows directory durability.

## Absolute paths

Unix root paths such as /pumpkin are absolute on Unix and root-relative on
Windows. Synthetic forbidden-path fixtures must first satisfy the production
platform's absolute-path requirement to reach the intended Pumpkin/traversal/
length/depth check. Windows root-relative paths remain explicitly invalid.

Fixture-derived absolute paths preserve legacy marker and overlap protections
without accessing any real Pumpkin installation. The probe/namespace/epoch test
keeps its portable read-only and stale-epoch checks, distinguishes confirmed Unix
load from the actual Windows DirectoryUnconfirmed refusal, and retains exact
file/marker/writer-fence assertions.

## Qualification boundary

The baseline Windows failure set was reproduced before this package and matched
the same13 platform assumptions on exact338471a4:1289passed/13failed/1ignored.
That observation is separate from a pass of these repaired tests. Each final
candidate requires its own full checks and independent review; a Windows pass
cannot substitute for Linux Unix-durability qualification. No game client,
native server, account, reference/JVM software or new environment is executed by
this test-only package. Actual gameplay acceptance and exact generation parity
remain separate unfinished gates.
