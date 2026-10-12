# Static native package audit

This Python standard-library tool inventories an immutable staged image filesystem.
It runs the installed `/usr/bin/readelf` metadata parser only. It never runs the
target executable, its ELF interpreter, `ldd`, OpenSSL, or any packaged library.
No third-party package installation is required.

```sh
python3 tools/native-package-audit/audit.py --root /path/to/staged-root --manifest /path/to/manifest.json > audit.json
```

Exit status 0 means the supplied inventory matches the inspected files and every
reported DT_NEEDED entry has a library inventory entry. Status 1 indicates a
manifest, file, hash, SONAME, interpreter, metadata-helper or dependency issue.
This result does not establish that a loader can find or successfully load them.

Manifest version 1 has an `executable`, optional `interpreter`, and `libraries`
array. Every object requires `path` and lowercase `sha256`; each library also
requires its unique `soname`. Include all transitive ELF dependencies, including
libc and compiler runtime libraries where required. Paths are interpreted inside
the staged root; absolute image symlinks also resolve inside that root. Traversal
outside the root and symlink loops are refused. Expected hashes must come from
the owner's independently reviewed package inventory, not from an untrusted file
being checked against itself.

Illustrative template only: replace all zero hashes and paths with reviewed inputs.

```json
{
  "version": 1,
  "executable": {
    "path": "/opt/ironleaf/bin/server",
    "sha256": "0000000000000000000000000000000000000000000000000000000000000000"
  },
  "interpreter": {
    "path": "/lib64/ld-linux-x86-64.so.2",
    "sha256": "0000000000000000000000000000000000000000000000000000000000000000"
  },
  "libraries": [
    {
      "soname": "libcrypto.so.3",
      "path": "/opt/ironleaf/lib/libcrypto.so.3",
      "sha256": "0000000000000000000000000000000000000000000000000000000000000000"
    }
  ]
}
```

JSON reports ELF class/machine, interpreter, SONAME, DT_NEEDED, raw RPATH/RUNPATH
strings, image paths, symlink-resolved paths, expected/actual SHA256, and explicit
dependency-to-package mappings. All manifest objects are inspected, so transitive
dependencies are checked too. RPATH/RUNPATH strings are retained verbatim, including
`$ORIGIN` and empty search components; this tool does not expand them or implement
the dynamic loader's search rules. It does not qualify symbol versions, ABI,
provider selection, crypto behavior, CA roots, DNS, sockets or process containment.
No crypto, socket or runtime qualification is authorized or performed by this tool.

Use a trusted, immutable staged root. Concurrent mutation creates a hash/metadata
race; the tool is not a hostile-filesystem sandbox. Manifest input is limited to
1 MiB, libraries to 128, each object to 512 MiB, and each readelf call to 10 seconds.
Accepted helper output is limited to 4 MiB; its temporary output file can grow
before helper exit. The metadata parser itself processes untrusted ELF input and
must be a maintained system tool. Hash equality is not provenance verification.

M80's native build script links `crypto` dynamically without a runtime search-path
instruction. Its HTTP candidate separately retains `openssl=0.10.81` despite
using rustls for HTTPS. Include `libssl.so.3` if the final executable's DT_NEEDED
requires it. No staged image or trusted native-package hash inventory is supplied
here, so no real image has been audited and no playability claim follows.

Synthetic parser/inventory tests use inert files and inject metadata; they run no
readelf helper, ELF object or cryptographic fixture:

```sh
python3 -m unittest discover -s tools/native-package-audit -p 'test_*.py' -v
```
