# M89 f335 closed runtime result

Runtime ID: `4c6cee8fa2b947a88338db2aaeedc059`

The exact independently reviewed package, bound to manifest
`fc5152cf15b5f27496c8bc27b77351758046b835c301d78f2929d2900be3bb1d`
and product commit `f335b2ee4cec1d2539a8eb44cd8c65c0d1dcff18`, ran all four
approved synthetic cases:

- `replacement-full`: PASS
- `replacement-pending-output`: PASS
- `replacement-encrypted-continuation`: PASS
- `replacement-early-input`: PASS

The matrix receipt records `all4passed: true`, four fresh native RSA keys, eight
fixture EC keys, distinct listener nonce hashes and CA/leaf identities for every
case, exact assertion success, and a visible terminal checkpoint in every peer
receipt. Every actor exited zero and its attach process was reaped. Each case
completed normal cleanup with no cleanup errors, stopped and removed all three
owned domains, then released capacity. A post-run Docker query found zero owned
containers, networks, and volumes.

An independent post-run review approved the receipts at this exact pin and
manifest. It confirmed that the matrix embeds the exact four case receipts; the
expected host/SNI exchanges, terminal checkpoints, cumulative cipher evidence,
pending-output timing assertion, early-input scope, actor reaping, and cleanup
ordering all hold. It also independently queried zero owned Docker domains and
found no private-key material in the evidence selected for this private branch.

Receipt SHA-256 values:

- matrix: `1834e19d33e5854c799f59d61c910ba62a50ad62d28503833df799c2cbb36a61`
- full: `885d47c38d4035301f104f7b9cc214ce473242ff7523c7e5385df83f53ed0ea1`
- pending output: `a86c6aaa2036a3de2397e9ac79aeb3d4f69629d0682cd71678ee690f92659889`
- encrypted continuation: `667e6aba23f71567ad472b0cc3704e452ca8424157e02be0b5112922d2964f7a`
- early input: `9403320c80a05b03d58bfc79fd03dae8cb18d979a02494aceb1cd42fbe35fc7a`

This is evidence for the closed synthetic fixture at the exact pin. It is not a
full client join, live authentication, public admission, production-world,
deployment-host, Railway, or gameplay-readiness result. `LaunchPermit` remains
unchanged and closed.
