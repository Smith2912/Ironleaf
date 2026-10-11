# Exact M69 native smoke qualification: parent relay

Parent reports execution of the immutable M69 commit
e67b019e44f430695249fb33e8daf14e0a6ea99f in its separate qualified environment.
This source worker performed no foreign linking, OpenSSL execution or environment
substitution. The newer M70 revision is not covered by this receipt.

Independent actual-code review gave conditional GO for one bounded offline fixture
after exact link/loader custody. Both isolated M69 candidates compiled/linked;
native-feature Clippy, compilation-only public-header ABI probe and all57 declared
symbol exports passed. All142 qualified headers matched. Only
ffi::tests::qualified_native_worker_pairs_and_retained_cfb8_fixture ran:
one passed, six filtered, four keys,0.158s wall and0.0955s CPU.

The worker's actual mapped libcrypto.so.3 SHA256 was
9761787211f072a53ca6477f71a2d9ba9813456208b4f785983f74b82e8db906.
Parent observed built-in default provider, no external provider/engine, and
NO_LOAD_CONFIG as first native call in the fresh controlled worker. The container
had no network,256MiB, one CPU,32 PIDs,64 descriptors,12s wall and5/6s CPU limits.
The child was reaped, no OOM occurred and the container was removed. All20
candidate source hashes remained unchanged.

This is exact pinned paired-RSA/retained-CFB8 smoke evidence, not online admission,
an application oracle/optimized timing/secret-destruction proof, native fault
injection or a reusable server adapter. M69 had no explicit native ERR queue
normalization and retained its global one-context-construction attempt. M70 adds
new DER/SHA1/error-frame and transport/service custody source; it requires its
own immutable review/qualification handoff. Dynamic link search alone never
establishes the loaded library; actual mappings remain mandatory.
