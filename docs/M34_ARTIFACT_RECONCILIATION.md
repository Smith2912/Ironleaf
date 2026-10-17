# M34 final artifact reconciliation

The final exact hash check found that compile-only all-target fixture linking had
rebuilt target/debug/ironleaf-status-host.exe. M33 added compile-time-only Java
retained-size statics; dependent host linking can replace its existing executable
even though the M23 source is unchanged and the host is never launched. The same
rebuilt bytes are also present at target/debug/deps/ironleaf_status_host.exe.

The executable remains 324608 bytes. Its earlier SHA256 was
5A86A155C0C03D5E307E4C08872C799D16D30F207297DF2CADBB229A22C9AAE0;
the final compiled artifact SHA256 is
D2FD3EFE6CAD1E9642D518C0A6E7ACA6474C80ACB05CCAB5C42A7760010D0586.
No preserved copy with the earlier bytes was found in this task workspace, so exact
artifact-byte preservation cannot be claimed. No attempt was made to launch either
artifact or manufacture matching bytes. The earlier M33/M34 documentation statements
that the executable remained byte-identical were incorrect and are corrected here
and in their current validation/review records. Earlier milestone hash observations
remain historical evidence, not the current artifact identity.

M23's source remains unchanged, all fixtures/executables remain unrun, authentication
stays fail-closed and recovery capability Unsupported. Main, wave04, old fork edits,
retained attribution and Railway are unchanged. This documentation-only correction
changes no reviewed implementation or compile result and makes no runtime claim.

Future artifact-preservation checks should hash and save the required executable
before compiling dependent libraries/all-target fixtures, then verify that saved
copy independently. An unchanged source diff cannot establish unchanged binary bytes.
