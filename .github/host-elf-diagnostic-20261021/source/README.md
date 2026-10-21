# Narrow failed-provider ELF diagnostic source

SOURCE ONLY, pending ROOT review. No probe, publication, new workflow, model or
reference execution was performed. This packet is not another reference capture.
The first worker run39677965009 failed before Engine/Docker/JVM with an ELF parser
refusal. Its offending path/type/machine/flags remain UNKNOWN; ET_REL is only a
hypothesis until actual diagnostic output identifies it.

The copied collector differs from frozenV3 only by one context initialization,
one parser-call replacement and one helper. Reversing these reproduces the whole
original source byte-for-byte (statically checked). The parser/codec, all owner,
mode, nofollow, singlelink, hash/bookend,2048entry,512MiB/depth16 and terminal
failure rules are unchanged. Unsupported ELF is never skipped or downgraded.

The helper taps the existing charged parser read_at(0,64) window: ZERO additional
body reads, at most64 cached bytes. On refusal, while the original file FD is
held, it records exact canonical source at open/kind/policy, headerhex/prefixSHA,
declared class/byte order/type/machine/flags, parserreason, original/opened/final
FD/currentname identities, held-parent bookends and counters before/after. It
rethrows the same refusal. A header prefix hash is not a complete file hash.
Missing/changing identities, absent header or an expired clock remain explicitly
unqualified. Existing_file finally still closes its descriptor.

The explicit metadata entry expects canonicalPython3.12 -I -S -B and arguments
--metadata-only <ROOT-reviewed MANIFEST SHA>. It verifies own controls using safe
held ancestors/fullSHA/bookends, preloads exact own modules, hashes canonical
/usr/bin/docker as data only, and invokes strictinspect_python ONCE. No Engine,
Docker execution, image/mount, subprocess/network, artifact/JRE/JAR or JVM route
exists. No rejected/usr/local/bin or/usr/lib/jvm route is inspected.

One STARTED clock covers source-control setup and collection:58soft/60absolute.
The original collector already has58/60; explicitminclamps are documentary,
not repair of an original300s defect. Owned source reads remain<=128KiB and are
separately counted. There is NO final full body pass/cap raise: initial held-FD
sourceSHA/bookends bind the immutable compiled bytes. Output includes the actual
source_manifest_sha256, initial source_controls_verified, counters/context and
all runtime/provenance/reference flagsfalse. JSON<=64KiB; refusal exit2.

Five focused model SOURCES cover unchanged ET_REL refusal+one64-byte charge,
changed-name/terminalpoison, preheader error/no diagnostic read, original512MiB
read limit before IO, and expired clock/no late metadata. They use the unchanged
actual parser and explicit FD mocks. ALL FIVE UNRUN. ROOT owns their validation
and any exact metadata-only job admission. No resource/hostpolicy/save/product
change or automatic reference retry is included.
