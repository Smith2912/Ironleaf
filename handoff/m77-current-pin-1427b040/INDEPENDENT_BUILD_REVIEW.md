# Independent current-pin build review

Disposition: **APPROVE exact-byte build-provenance packaging only.**

The independent reviewer did not execute any generated binary, fixture, test,
server, or container. This approval is not runtime qualification.

- `fixture/qualified-worker`: 67,118,840 bytes; SHA-256 `56f5825caaca9d61631feed40f3e39153804c52bbf02c70eb305537a3219cb97`.
- `fixture/qualified-ignored-receiver`: 71,819,200 bytes; SHA-256 `b81ce7ff97258ac1d63107033d06404bcc77e1f4e5de4bdc7e8afc463da41e0f`.
- `fixture/cfb8.so`: 15,456 bytes; SHA-256 `1be165f991ea891e4a5ff25926b62e22ba58538f736d29c2a6e385276e7312ef`.

Reviewed evidence:

- Worker receipt SHA-256 `0aa4eb9c680f76ae2a521f18f670c2e1cf1c6d51deaa0d9116ffe7aa80017407`; locked/offline build and Clippy passed; runtime false; unchanged lock `542fba7fff840a4ead6234631ff0b39374c8d35ee4d2be1d5689bea906c7160e`; 377-source input manifest `f3576c64c829285b40ae2a5a88720fff1bd289de653b8fa1533c613670adc934`.
- Combined receipt SHA-256 `282fc5b6b3535f97ef6172e0bff6342461e2e36558cbd26cb81189f3ac2b6eb7`; test compilation used `--no-run`; runtime false.
- C receipt SHA-256 `162a96c4070c8d43af439bafe921e7318549c93320f7879e55c79bc44bfc5ca4`; exact source, compiler identity, hardening argv, and output bound.
- Current-pin constructor/static audit SHA-256 `8e96c8d11812e206face5e46c2845f7b2f3bc5d900b087df339abaa4f1608971`; seven objects rehashed, relocations resolved, expected dependencies/runpaths/immediate binding and C exports confirmed, with no crypto symbol-interposition collision.
- Loader identities: libcrypto `9761787211f072a53ca6477f71a2d9ba9813456208b4f785983f74b82e8db906`; libc `9792e3cbb541c8f44c7acf5f14f4022ea62998ecc787d326bed4d8b6547dfd92`; libgcc `30c61ab012a4241bed033725a09b61f5fdd3bb7df95ee852d0b096520524c7af`; loader `c8438e4fde1934e61c88311633f00949ff645d5c04cdb8671fa3d78164d2f307`.

The original lock repair and later replacement-driver additions alter only
workspace path-dependency metadata; reviewed registry identities/checksums stay
unchanged.

Residual boundary: static inspection cannot prove universal transitive
libc/loader runtime behavior. The manifest must remain explicit that
`runtime_executed: false` and `runtime_qualified: false`.
