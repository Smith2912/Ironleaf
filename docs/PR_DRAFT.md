## Description

Adds bounded original host persistence and a connected one-chunk edit/checkpoint
slice. ILCF v1 wraps the original named NBT chunk record with a checked generation;
loads validate coordinate identity and never replace malformed data with emptiness.
Expected disk generation prevents a stale editor from overwriting a newer record.

The host uses a cooperating-writer lock, generated coordinate paths, regular-file
checks, bounded buffers, create-new temporary files and write/flush/sync before
same-directory rename. Failures before rename preserve target; a rename error can
have uncertain visibility and requires manual inspection. After replacement,
directory-sync uncertainty returns the visible generation rather than an ordinary
write failure. Windows directory sync is unconfirmed by this portable implementation.

The private edit owner binds prepared snapshots to revision, contents and generation.
Checkpointing rejects stale tokens before I/O. Visible acknowledgement advances
generation but clears dirty only after file-and-directory sync API success. This
is not proof of power-loss durability or recovery, and hostile root mutation and
noncooperating/network-filesystem writers are outside the trusted-root contract.
Eight library crates provide a concrete original edit/save/reload boundary, without
a runnable server or Minecraft packet, gameplay, registry or vanilla-save mapping.

## Validation

Four teams reviewed implementation, contracts and error paths. Formatting, offline
two-job compilation, test linking with --no-run and clippy evidence are recorded
in VALIDATION.md. Source fixtures include actual filesystem operations but were
never executed. No tests, servers, clients, vanilla oracle or automated joins ran.
Windows compilation cannot establish runtime behavior or validate Unix-only paths.
No performance, compatibility or crash-recovery claim follows from compilation.

Java26.3 metadata identity is separate; supported profile resolution stays disabled.
Main, review branches, old local changes and Railway remain separate and preserved.
Human review/PR opening and all runtime acceptance remain with the owner. Next is
bounded host application lifecycle, then transport only with verified schemas.

> This description was drafted by an AI agent (Codex, GPT-6).
