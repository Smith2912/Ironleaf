# M87 reviewed literal disconnect and final-frame continuation

Base M86:6470c9f1f1759f0c65c2c4813fb9110e263d876a. Admission remains closed.
Parent relayed facts-only reference pin70d6596173e53d4191e0b815ccc6f1af45bda098:
protocol777 PLAY clientbound Disconnect ID0x20; one trusted context-free Component
encoded as network NBT. Plain unstyled literal/no siblings collapses to root
TAG_String08 plus unsigned16BE modified-UTF byte length and text. No root-name,
optional flag, VarInt-string/blob length or trailing TAG_End. Empty literal valid;
null/EndTag invalid. General modifiedUTF NUL=C0 80 and supplementary UTF16-surrogate
units use6bytes; encodedstring65535 bound, still subject to outer transport caps.
Evidence chain supplied by parent: GameProtocols.java68 registration index32;
ClientboundDisconnectPacket.java10–12; ComponentSerialization39–44/99–117;
FriendlyByteBuf467–475→NbtIo.writeAnyTag371–375; StringTag.write60–61/writeUTF.
No implementation/source/archive was fetched/copied into this executor. These
are finite wire-source facts, not native/client/runtime delivery proof.

Original new play_disconnect codec deliberately supports only printableASCII
literal reasons<=128bytes. Empty works; NUL/control/unicode/general components,
null/EndTag, truncation and trailing data refuse. RootString+u16BE layout is exact.
Original Bye fixture packet20 08 00 03 42 79 65, no-compression frame
07 20 08 00 03 42 79 65. Wider components/modifiedUTF remain unsupported.

Normal launcher precomputes fixed"Private playtest finished" frame under original
start clock BEFORE any editable session/native work, so encoder/allocation failure
cannot discard accepted edits. After output-only quiescence it polls the retained
same final frame through reserved shutdown credit1/512, shared1-second drain
window, originalwhole deadline, and at least2seconds before whole cutoff for
teardown/save. Partial/pending writes keep exact plaintext/cipher suffix; native
bridge preserves actual final count after intentionalclose. No new reads/ticks/
control requests, no quotareset/extension. If quiescence or final drain cannot be
confirmed, it closes/reports error and still hands actualworld back for checkpoint.
Actual write count is not peer receipt, world save or whole-worker cleanup.

M86 review defect fixed BEFORE this launcher call: once shutdown suffix is staged,
wrapperordinarypoll/poll_quiesce/tick returnShutdownInProgress withoutclose or
falseQuiesced. Onlysame-frame continuation advances; observed final completion
is idempotent withoutsecondstage/write. Regression covers1byte theninterleaved
calls, originalfixedBye frame, completecontinuation and stageonce. Synthetic
caller-reported counts are not physicalsocket/authentication evidence.

Rust1.99/max2jobs:857defaultworkspace tests,format/check,workspace/nativeHTTP
alltargetClippy-Dwarnings,native--no-run testlink/releasebuild passed against
supplied359/novendoring. Nativefeature/runtime/client tests UNRUN. Logs
/tmp/ironleaf-m87-{workspace-tests,workspace-check,workspace-clippy,native-clippy,
native-no-run,native-release,fmt}.log. No registry/lock changes.

Unsaved policy unchanged: terminal-onlybest-effort. Actualmodelacceptance is NOT
committedcheckpoint untilactualsyncreceipt; failedIO can loseunsavedmemory atCLI
exit. Existingmarker remainsfail-stop reconciliationfence, notrecoveredbytes.
User accepted disposable first-playtest world semantics on2026-10-12 after being
asked whether a crash could lose recent edits: "yeah thats fine for the test world".
Terminal-only best effort is therefore accepted for this bounded test; stronger
commit-before-success redesign is not a first-test prerequisite. This choice does
not apply to the legacy world, promise saved player progression, excuse dishonest
save-failure reporting or qualify runtime/host behavior. No unbounded retry, extra
I/O privilege or fabricated durability guarantee. All other gates remain closed.
Current acceptance checklist: FIRST_PLAYTEST_ACCEPTANCE_CHECKLIST.md.

No gate removed, listeners/liveauthentication/nativeTLS/client/runtimefixture,
blockedM77 reroute, deployment/Railway/legacydata changes. Platformhost/worker/
residualdispatcher/runtime/IOcleanup/capacity/watchdog anduserjoining remain
unqualified. Image/native/notice/registry prerequisites unchanged, noM87image.
