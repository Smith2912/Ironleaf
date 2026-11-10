import java_syntax
from focused_gate import accept_focused
import ctypes
import base64
import struct
import zlib
import hashlib
import json
import os
from pathlib import Path, PurePosixPath
import re
import selectors
import shutil
import signal
import stat
import subprocess
import sys
import time
from receipt_logic import canonical, encode_settlement, inventory_digest, unique_pairs, work_phase_deadline
from supervisor_case_gate import phase_bytes, check_mock_evidence
from batch_gate import accept_batches
from log_acceptance import accept, accept_full_suite
from native_adapter import cases_manifest, seal_provider, check_provider, emit_raw
from log_acceptance import accept_native_domain, accept_native_entry, accept_scratch_suite

COMMIT = 'e94076b2d7845059b01b70ffdd6549082d8ddbbd'
TREE = 'bd62b6faa7ca24994f94fa0ba8cd240f9beceb60'
MIB = 1024**2
TOTAL, EVIDENCE, FLOOR = 8192*MIB, 32*MIB, 512*MIB
SOURCE = BASE = None
ENV = os.environ.copy()
START = float(os.environ.get("IRONLEAF_CI_STEP_STARTED", time.monotonic()))
events, known, ancestry = [], {}, {}
console_bytes, result_emitted, qualification_passed = 0, False, False
phase = "initialization"
allocation_disappearances = 0
supervisor_identity = None
FILES = {'Cargo.lock': '6a43397bcc693d1324065b81878e114bc87167efb2e33e1fd532578b88fb8f1e', 'Cargo.toml': '168fb350bc36c38e5f15b6d56025ef02a9fb779ef2959455f3a2a836544caba4', 'crates/ironleaf-host/Cargo.toml': '2ac64d99bb2df74fc3ee8c74764992d089cbc042bbddd4e427fe67cd35cb3826', 'crates/ironleaf-host/src/candidate_bootstrap.rs': '315f926f30bccdf4d2a056d07dc782a9d638c595ee71a5d8c0abcea43baa28eb', 'crates/ironleaf-host/src/configuration_only_core_tests.rs': '91ad21088da0a173275c898d88515e3c4f449e3a4268320eb9c9e6d8175df912', 'crates/ironleaf-host/src/diagnostic_connection.rs': '9d0620092e3ec638bb5954cfcef1bdfd23c9a5fd3d8d59047327e2fd0fa662b8', 'crates/ironleaf-host/src/lib.rs': 'bc6f551c44d2ac05caf1d8d151463b7a89086697b3b097f1619e816ef23d2692', 'crates/ironleaf-host/src/shared_actual_transfer_tests.rs': '9ab994d377355c41199ee001a3e19f98f930371f88662a7f007283e95c6ec4d5', 'crates/ironleaf-host/src/shared_loading.rs': '041b71829b3cc16a51984e9cdb7720fb101e72500683e677e0fb83446f1e12f3', 'crates/ironleaf-host/src/shared_loading_tests.rs': 'b3bfae2aedb1f772eb55e6eabf10b4953076d48a00a64a257984eb663fc4ce5e', 'crates/ironleaf-host/src/shared_loading_transfer.rs': '406d57028338798201cdd897ee84f54aa888e83fc0942a1d49cdf2f976d9fa5d', 'crates/ironleaf-host/src/shared_loading_transfer_tests.rs': '13db45971ffca8e961ad3ba224b0239f3bedaa5a209f05e2336a51819aa33e6c', 'crates/ironleaf-host/src/shared_play_ingress.rs': '90118f04bd0a08c5be76254619a70e5626ee46225ef4f07e54ced1a1c5a433d8', 'crates/ironleaf-host/src/shared_play_ingress_tests.rs': '85b2456afef4846d2be694758d3cfd0bb3a8961963e3ebbd394337390cac8d9f', 'crates/ironleaf-host/tests/candidate_bootstrap.rs': '264930343e0ba3d3c026df70d40d4c2d55b265c9714db7311734b6540e629535', 'crates/ironleaf-host/tests/candidate_bootstrap_coordinates.rs': 'e7ddfa7776b5e640fbc2abf5d5279c535792c6be8c97ea37d4e1c878ac44eaeb', 'crates/ironleaf-integration/src/action_sequence.rs': 'f13a0a945b78cb30f5d469acae6d605464896b299efdfae4379d4c376352fbae', 'crates/ironleaf-integration/src/controlled_mining_policy.rs': 'c24002043aa8499bb3aeb9bf96c6f51a2feb4f8a592c03558edbd273276b45d7', 'crates/ironleaf-integration/src/fractional_survival.rs': '537a360199a47050136bcfac9e768fc48d6f669a75d0bfdb5c35128d24cdf863', 'crates/ironleaf-integration/src/lib.rs': '59de42dc3e9fbe1a09b61ca5c71da81474b2453b8f9e93884af0b989fe90fd6f', 'crates/ironleaf-integration/src/loading_level.rs': '539d11c1924bf93bd4a1683279a73d60b175dddb6d1fd3990fea2c5f6c485c16', 'crates/ironleaf-integration/src/loading_state.rs': 'c7cd8ccf3acd2c15e6fa5ee34589e9cc1cf3df027bec32fec2f858444b007ab0', 'crates/ironleaf-integration/src/mining_progress.rs': '885a4212de0245b95c54be3bd1e837d253568cf7aacd5f2408fb9e9bf5044c75', 'crates/ironleaf-integration/src/peer_inventory.rs': '1391a412809f80b8edd14eea9fb5d79e08d9f8dbb37a4b6399c47441dd2ee140', 'crates/ironleaf-integration/src/peer_inventory_shared.rs': '63145736b06a356b25e5ceef253b5ae5f9d0e721e28abe809961f4c4afd7a91e', 'crates/ironleaf-integration/src/peer_publication.rs': '48bb04bda278d02ab1fa3c30117810b3bd16293f97643c6a0638b972a1063d7f', 'crates/ironleaf-integration/src/shared_alpha_owner.rs': 'ef59bf8e818a73e3630bc6d6f6c37bb6c8196e7a06c055419e7950135e77355a', 'crates/ironleaf-integration/src/shared_alpha_peer_tests.rs': '5b694b71ceb59027d58699cc38c2fe9502ba09e4dabfaf36e8009d714b6bf76c', 'crates/ironleaf-integration/src/shared_association.rs': 'f8d61f02797ee2244e6c8a6ec839abbffb4fb09b35afe6f09d2cc5c7132174c0', 'crates/ironleaf-integration/src/shared_guarded_plan_tests.rs': '30265a41e7b79f2025371b23469d8deb139c2eafa410522d69ce1cdf8110cc51', 'crates/ironleaf-integration/src/shared_initial_plan.rs': 'c8cd8ebdb613fbeb03d4cfc2e512c7cb6c1d2ac213678e07487d5472633cb0d2', 'crates/ironleaf-integration/src/shared_initial_plan_tests.rs': '1f7e286e29c2580d4e5611b27124bfd6f30fe99195f923de056b182af43c789c', 'crates/ironleaf-integration/src/shared_item_credit.rs': 'baf2f29c29199ff849e845a8926169a57316397306cdaac93c1968f8452f9969', 'crates/ironleaf-integration/src/shared_item_credit_tests.rs': 'e1713982d5da2d10138c403ffd095e004b73aab425a6d6062c0df0873be9a335', 'crates/ironleaf-integration/src/shared_item_publication_tests.rs': '027c0e4102fd68467a5d7cad759c4cdce458c7cf51469dd59c781ab8c7ddc566', 'crates/ironleaf-integration/src/shared_live_ground.rs': 'b3b0fb6024aaf791704af244889d290050e60d5d1f7fed8296269e6a3c008db2', 'crates/ironleaf-integration/src/shared_live_ground_tests.rs': '0f8bceef2cd5e3d3ce339812a085f8fcecac732195e471e244308173214d3304', 'crates/ironleaf-integration/src/shared_loading_transfer.rs': '41570f6cd6a3ce2c6ecba140755cf1bba9f785550ddb091b605544c91877457e', 'crates/ironleaf-integration/src/shared_loading_transfer_tests.rs': '25b6e54bb981fdbc7be158874d259b3ced59e8c848474baa021e23ea798b8f1d', 'crates/ironleaf-integration/src/shared_model_api.rs': '3b79698b6bec8a43daf91eaac562de06f38ca87336ac34fb7a08379778eec5ae', 'crates/ironleaf-integration/src/shared_motion.rs': 'ca2a5ce4cf3d6022bc58f6927a7effcc3bc58986e5cca69dda88e7877020e6a4', 'crates/ironleaf-integration/src/shared_motion_tests.rs': 'ec1c41861f6a4a74fed77ba1e6f6c67c0915625a09bd151c26fa5cf55cdf2bd7', 'crates/ironleaf-integration/src/shared_v2_activation_tests.rs': 'ab72172afa3be85b81cc447274d74044c0065dcd343bfd926c7d5a0c17155ed6', 'crates/ironleaf-integration/src/shared_v2_checkpoint.rs': '6e00fb8437f8ed06660361da8c5678dc4ca238eb1e965788591046133045f703', 'crates/ironleaf-integration/src/shared_v2_checkpoint_tests.rs': 'b5a190ef7e8861aa3a5f2abf5d012c26a6ec38af2c196b68a402814d849545b7', 'crates/ironleaf-integration/src/shared_v2_items.rs': '21c67181a2ec68b6cfb25d929b78597c6617918b7a9015c96cc12945e06e698b', 'crates/ironleaf-integration/src/shared_v2_items_tests.rs': '50193a38ed668945abc13ec8d74a5ce0a1495e9423c126f6c483051d6236f449', 'crates/ironleaf-integration/src/shared_v2_play.rs': 'b1a918692503b3b7dcdb820881bf5e50645480ff2509716d3364eb8be6a10dbf', 'crates/ironleaf-integration/src/shared_v2_play_tests.rs': 'ab877a4560668249b6fef2f06fac8b94087659253b7fd58b8d1442b586ccb8b5', 'crates/ironleaf-integration/src/shared_v2_recovery.rs': '46f3cc837c388f9915e2e9c9a7b7e1f7e23a5bb2722e7390841523365ae8a849', 'crates/ironleaf-integration/src/shared_v2_recovery_tests.rs': 'd372211a22012e6080cb1cb11b345429320a52cdc37f47d2ee9615ab48734db6', 'crates/ironleaf-playtest-host/Cargo.toml': '261d36c7ba764fa27d9175f19554ad53d8600cc085efddfebaeb23203ad030cb', 'crates/ironleaf-playtest-host/src/assembly.rs': '5fa79010c33548c4673e773280907b006d74215d49b47bdbd0c93342e412c8c2', 'crates/ironleaf-playtest-host/src/bin/ironleaf-playtest-controller.rs': '0b730ce1fe3820bd8dd2ca00f7ea5c6ad138187e5a652e3693f24813b93b24f1', 'crates/ironleaf-playtest-host/src/bin/ironleaf-playtest-supervisor.rs': '4f7c3f7bb0188e8f86d7baa75c2fa9e960382979c394c3cc105f46e04e112dbc', 'crates/ironleaf-playtest-host/src/config.rs': 'b7bb5aaf588eb796662ddcfeeed49356d0f08a80b1fb8b274667943f2ac0cfa5', 'crates/ironleaf-playtest-host/src/controlled_alpha_worker.rs': '42368b1103ee209a6b6317f9b800e76f7cb1d56b51ff19e2a1a526e50d25cb5c', 'crates/ironleaf-playtest-host/src/controlled_resident_loop.rs': 'fb7396910f97f8b23002c95381bd053211025ecd7f36b6afa859a8ef75b15d3c', 'crates/ironleaf-playtest-host/src/guarded_startup.rs': '916550e2c8386b1751349b2a1eb10ed3d17af92065f906b7dc486777022189c0', 'crates/ironleaf-playtest-host/src/launch.rs': '042ea5a5712b227b06afe4aadb235821e4fc5a5feaae3a42a0112142221a4e6b', 'crates/ironleaf-playtest-host/src/lib.rs': '2f60fb7cc11e02793ba180a49ccd019f565fdd2beb478aebb2e7056ef0928e9e', 'crates/ironleaf-playtest-host/src/main.rs': '53dd5f95e1613c945bde8dfb58e168780559ef2a7a2ed5ee54d98fb0f55bd12f', 'crates/ironleaf-playtest-host/src/runtime.rs': '7b7e0d08ba23c91ed7915add13aa3b0f308155ee3232ee1e7ea5bbe5d67487bb', 'crates/ironleaf-playtest-host/src/session_loop.rs': 'e2d77ce0f65bc21e607174878bbad2bde4f7811fe259048af20817e09a4f3771', 'crates/ironleaf-playtest-host/src/session_pipeline.rs': '808cee0c8224f83446fa8be064403a5d864a65599e0bd62bb454ee7702be81dd', 'crates/ironleaf-playtest-host/src/shared_alpha_worker.rs': '6fdb1b05dc3157215cb8a3fc8abd07aa4fe26bbb3b1c30568e3fb106f150fbc0', 'crates/ironleaf-playtest-host/src/shared_config_terminal.rs': '2f785a9501e3abdaa679b2b3a99d44948eae0ed93051b587349655c370bb726b', 'crates/ironleaf-playtest-host/src/shared_frontend.rs': '870910d12e29896bb5a91e75ab7981b7f5d75a6ae3ca037dd833da91acbff727', 'crates/ironleaf-playtest-host/src/shared_play_terminal.rs': '62b77b9f3fbfc6d653fbbd1fbb7ccbb2eecd8b8fed1b9fd40b6e5f4187f5798d', 'crates/ironleaf-playtest-host/src/survival_session.rs': 'cc0aae0a077845059798c22bed9cf36060bf48e2b4dd65a017a7865ecc570bbd', 'crates/ironleaf-sim/src/ground_items.rs': '6d3549912efdb40db4d3badee254a45e2da37a9c747dcedb308cc23ee7a410d9', 'crates/ironleaf-sim/tests/ground_items.rs': '7fe9b36e22e383081f48134e972a65bfb08d96463f74be762ed348d176ca42d9', 'crates/ironleaf-storage/src/host/shared_alpha_v2.rs': '2db4cf60ef8c8f854e7ab3830fa6283020c50cc56595276852c8d1f8fac3d3f6', 'crates/ironleaf-storage/tests/shared_alpha_v2.rs': 'fd8599397e82988c2171e1536160590fe537fc0a2ff998f1e3b4e7217609fb1a', 'scratch/auth-admission-candidate/Cargo.lock': 'b3a87a5f8b6fe11c396914a5932b3e85a1e42b5850ffbf72ee83731697be61e7', 'scratch/auth-admission-candidate/Cargo.toml': 'e6d81e762e61e5b0f2db68d3f847bdd1a1567e65433622cdedf7e93aa5121392', 'scratch/auth-admission-candidate/src/actual.rs': '845662014d443d7a1ebf4867a2671eeb7b4bdd7053910d062c38dd8310510799', 'scratch/auth-admission-candidate/src/actual_retention_tests.rs': 'fb4b9f6398b31c1153cdc3109fdc5acb1fd9e9630ff11bbc3792b39edbbd3503', 'scratch/auth-admission-candidate/src/lib.rs': 'eb98af2ff130a4959b0f0d5916423afc3b1660c35d7866a3d956807815c92ee7', 'scratch/auth-admission-candidate/src/listener_session.rs': 'b88dcc70932755745e8684b2d56b3e5699507089c3b4b9f0c49578eaefcd0f17', 'scratch/auth-admission-candidate/src/socket.rs': 'a32e108cccdba3f4de917f5830cfabd3278c062fccdadc75a7a63916ac1d3bb5', 'scratch/cipher-cutover-candidate/Cargo.lock': 'f8846942928c0503f79df14bbf9e8e6ec222c4c87913f8387f2e327c4bb39ce7', 'scratch/cipher-cutover-candidate/Cargo.toml': '2a64ae81405fade107d797e45c3e2d6c3f9d4d950e9863642574b5c079fedd02', 'scratch/cipher-cutover-candidate/src/lib.rs': '602522f4d001eba101dbe19ec879159984537f513c1bbbafb74549c3ee1f54f4', 'scratch/cipher-cutover-candidate/src/owned.rs': '075beb5bbc56e332236d207f98dd0a11e5bda62e4a774ccf6429a10f578cb720', 'scratch/cipher-cutover-candidate/src/policy.rs': 'be4765ad564174df6e78a738b82aa2bc04528bdc754180a38f87854f630a733f'}
TESTS = ("two_actor_cursor_table_and_wear_roundtrip", "custody_tamper_and_cross_type_offsets_refuse", "malformed_truncated_and_wrong_version_refuse", "ground_once_and_owner_associations_are_validated", "late_ground_corruption_and_table_owner_encoding_are_refused", "typed_and_encoded_tamper_refuse_without_cross_type_offsets", "explicit_world_and_profile_binding_is_required_without_mutating_input")
def error_details(error):
    return {"type": type(error).__name__, "filename": getattr(error, "filename", None),
            "phase": phase, "message": str(error)[:1024]}

def emit_java_evidence(result):
    """Retain reported Java facts using the existing bounded raw transport.

    The role is syntax-only; this is neither a native crypto verdict nor a
    reference observation. Incomplete failures retain only facts actually seen.
    Environment values and the whole runner receipt are deliberately excluded.
    """
    from native_adapter import emit_raw
    plan = globals().get("java_plan")
    preflight = None if not isinstance(plan, dict) else {
        key: plan[key] for key in ("source_identity", "jdk", "release_version") if key in plan}
    fields = ("label", "argv", "cwd", "pid", "group", "leader_birth", "supervisor_identity",
              "java_observed_exe", "exit", "timed_out", "stop_confirmed",
              "reader_eof", "readers_closed", "outputs_closed", "logs",
              "primary_failure", "stop_failure", "log_finalization_failure")
    proofs = [{key: event[key] for key in fields if key in event}
              for event in result.get("events", [])
              if event.get("label") in ("jdk25-version", "jdk25-helper-compile")]
    evidence = {"schema": "ironleaf-jdk25-syntax-evidence-v1",
                "scope": "Pure JDK syntax/API only; no helper or Minecraft execution",
                "source": result.get("source"), "tree": result.get("tree"),
                "preflight": preflight, "phase_proofs": proofs,
                "compile": result.get("java_syntax"), "cleanup": result.get("java_cleanup"),
                "java_raw_bytes": result.get("java_raw_bytes", 0),
                "qualification_status": result.get("status"),
                "primary_failure": result.get("failure"),
                "secondary_failures": result.get("secondary_failures", [])}
    data = canonical(evidence).encode("ascii")
    require(len(data) <= 32768, "Java evidence exceeds retained metadata reserve")
    emit_raw("java-syntax", "json", data)
    return hashlib.sha256(data).hexdigest()


def emit_result(result, save=False):
    global result_emitted, qualification_passed
    try:
        result["java_evidence_sha256"] = emit_java_evidence(result)
    except BaseException as error:
        result["status"] = "FAIL"
        detail = error_details(error)
        if result.get("failure") is None:
            result["failure"] = detail
        else:
            result.setdefault("secondary_failures", []).append(detail)
    data = canonical(result).encode("ascii")
    saved = False
    if len(data) >= MIB:
        result["status"] = "FAIL"
        result["summary_failure"] = "result reserve exceeded"
        save = False
        data = canonical(result).encode("ascii")
    if save:
        try:
            with (BASE / "evidence/result.json").open("xb") as handle:
                require(handle.write(data) == len(data), "complete receipt write")
                handle.flush(); os.fsync(handle.fileno())
            saved = True
        except BaseException as error:
            result["status"] = "FAIL"
            result["receipt_write_failure"] = error_details(error)
            data = canonical(result).encode("ascii")
    digest = hashlib.sha256(data).hexdigest()
    for line in encode_settlement(result, digest, saved):
        print(line, flush=True)
    result_emitted = True
    qualification_passed = result["status"] == "PASS"

def require(ok, message):
    if not ok:
        raise RuntimeError(message)

def allocated(root):
    global allocation_disappearances
    initial = root.lstat()
    require(stat.S_ISDIR(initial.st_mode), "allocation root is not an ordinary directory")
    total = initial.st_blocks*512

    def vanished(error):
        global allocation_disappearances
        path = Path(error.filename) if error.filename else root
        allowed = False
        if BASE is not None and path.is_relative_to(BASE):
            parts = path.relative_to(BASE).parts
            allowed = len(parts) > 1 and parts[0] in {
                "tmp", "target", "cargo", "rustup", "openssl", "openssl-3.5.9"}
        if not isinstance(error, FileNotFoundError) or path == root or not allowed:
            raise error
        allocation_disappearances += 1  # Deleted transient data occupies no space.

    for directory, dirs, files in os.walk(root, followlinks=False, onerror=vanished):
        for name in (*dirs, *files):
            path = Path(directory) / name
            try:
                total += path.lstat().st_blocks*512
            except FileNotFoundError as error:
                vanished(error)
    final = root.lstat()
    require((initial.st_dev, initial.st_ino, initial.st_mode) ==
            (final.st_dev, final.st_ino, final.st_mode), "allocation root identity changed")
    return total

def cgroup_path(value, mount_field=False):
    if mount_field:
        require(not re.search(r"\\(?![0-7]{3})", value), "malformed mount escape")
        value = re.sub(r"\\([0-7]{3})", lambda match: chr(int(match[1], 8)), value)
    path = PurePosixPath(value)
    require(value.startswith("/") and not value.startswith("//") and str(path) == value and ".." not in path.parts
            and not any(ord(char) < 32 for char in value), "noncanonical cgroup path")
    return path

def memory_headroom_from_text(meminfo, membership, mountinfo, read_text):
    """Pure parser plus injected reads; no assumption that mountpoint is hierarchy root."""
    values = re.findall(r"^MemAvailable:\s+([0-9]+) kB$", meminfo, re.M)
    require(len(values) == 1, "missing or malformed MemAvailable")
    available = int(values[0])*1024
    groups = []
    for line in membership.splitlines():
        fields = line.split(":", 2)
        require(len(fields) == 3 and fields[0].isdigit(), "malformed cgroup membership")
        member = cgroup_path(fields[2])
        if fields[0] == "0":
            require(fields[1] == "", "malformed unified membership")
            groups.append(member)
    require(len(groups) == 1, "missing or ambiguous unified membership")
    member = groups[0]; mounts = []
    for line in mountinfo.splitlines():
        fields = line.split(" - ")
        require(len(fields) == 2, "malformed mountinfo separator")
        left, right = fields[0].split(), fields[1].split()
        require(len(left) >= 6 and len(right) >= 3 and left[0].isdigit() and left[1].isdigit()
                and re.fullmatch(r"[0-9]+:[0-9]+", left[2]), "malformed mountinfo fields")
        if right[0] == "cgroup2":
            root, mountpoint = cgroup_path(left[3], True), cgroup_path(left[4], True)
            if member.is_relative_to(root):
                mounts.append((root, mountpoint))
    require(len(mounts) == 1, "missing or ambiguous cgroup2 mount mapping")
    root, mountpoint = mounts[0]
    require(root == PurePosixPath("/"), "hidden hierarchy ancestors cannot be qualified")
    directory = mountpoint / member.relative_to(root)
    while True:
        maximum_path, current_path = directory / "memory.max", directory / "memory.current"
        missing = []
        counters = []
        for path in (maximum_path, current_path):
            try:
                counters.append(read_text(str(path)).strip())
            except FileNotFoundError as error:
                missing.append(error); counters.append(None)
        if missing:
            # Kernel root lacks these NON-root-only files. Require both absent at the
            # actual '/' hierarchy root and an available memory controller; never
            # waive a nonroot/subtree/partial interface or unreadable controller.
            if not (directory == mountpoint and len(missing) == 2
                    and "memory" in read_text(str(directory / "cgroup.controllers")).split()):
                raise missing[0]
        else:
            require(directory != mountpoint,
                    "visible mount root has nonroot memory counters; hidden ancestors cannot be qualified")
            maximum, current = counters
            require(re.fullmatch(r"[0-9]+", current) and
                    (maximum == "max" or re.fullmatch(r"[0-9]+", maximum)),
                    "malformed cgroup memory counter")
            if maximum != "max":
                available = min(available, int(maximum)-int(current))
        if directory == mountpoint:
            break
        directory = directory.parent
    return available

def headroom():
    return memory_headroom_from_text(Path("/proc/meminfo").read_text(),
                                    Path("/proc/self/cgroup").read_text(),
                                    Path("/proc/self/mountinfo").read_text(),
                                    lambda path: Path(path).read_text())

def processes():
    result = {}
    for path in Path("/proc").glob("[0-9]*/stat"):
        try:
            raw = path.read_text(); tail = raw[raw.rfind(")")+2:].split()
            result[int(path.parent.name)] = (int(tail[1]), int(tail[2]), tail[19], tail[0], int(tail[3]))
        except (FileNotFoundError, ProcessLookupError):
            pass
    return result

def sample():
    value = {"elapsed": time.monotonic()-START, "headroom": headroom(),
             "free": shutil.disk_usage(BASE).free, "owned_allocated": allocated(BASE),
             "evidence_allocated": allocated(BASE / "evidence"),
             "transient_files_removed_during_scan": allocation_disappearances}
    events.append({"sample": value})
    require(value["headroom"] >= 128*MIB, "memory stop floor crossed")
    require(value["free"] >= FLOOR, "free disk stop floor crossed")
    require(value["owned_allocated"] + allocated(SOURCE) <= TOTAL, "8 GiB total exceeded")
    require(value["evidence_allocated"] < EVIDENCE-MIB, "evidence reserve reached")

def peek_exit(child):
    # WNOWAIT preserves the zombie leader/PID until scoped teardown is complete.
    require(child.returncode is None, "leader was reaped before scoped teardown")
    value = os.waitid(os.P_PID, child.pid, os.WEXITED | os.WNOHANG | os.WNOWAIT)
    if value is None:
        return None
    require(value.si_pid == child.pid and value.si_code in
            (os.CLD_EXITED, os.CLD_KILLED, os.CLD_DUMPED), "unexpected child wait state")
    return value.si_status if value.si_code == os.CLD_EXITED else -value.si_status

def owned_snapshot(current, group):
    require(supervisor_identity is not None and supervisor_identity[0] in current
            and current[supervisor_identity[0]][2] == supervisor_identity[1],
            "supervisor identity changed; no signaling permitted")
    leader = current.get(group)
    require(leader is not None and leader[2] == known.get(group) and leader[4] == group,
            "unreaped session leader identity unavailable; no signaling permitted")
    # setsid creates an exclusive session; retaining its leader reserves its ID.
    # A missed short-lived parent does not make its same-session child foreign.
    for pid, row in current.items():
        if row[4] == group or row[0] == supervisor_identity[0]:
            known[pid] = row[2]
            ancestry[pid] = [row[0], current[row[0]][2] if row[0] in current else None]
    for _ in range(len(current)):
        added = {pid: row for pid, row in current.items()
                 if known.get(pid) != row[2] and row[0] in current
                 and known.get(row[0]) == current[row[0]][2]}
        if not added:
            break
        for pid, row in added.items():
            known[pid] = row[2]; ancestry[pid] = [row[0], known[row[0]]]
    return {pid: row for pid, row in current.items() if known.get(pid) == row[2]}

def launch_identity(current):
    parent = os.getpid()
    require(parent in current and not any(row[0] == parent for row in current.values()),
            "supervisor has preexisting children; launch refused")
    # Single synchronous launcher + PR_SET_CHILD_SUBREAPER: any later direct
    # child is this launch or its kernel-adopted descendant, including new SIDs.
    return (parent, current[parent][2])

def signal_identity(pid, birth, sig):
    try:
        descriptor = os.pidfd_open(pid, 0)
    except ProcessLookupError:
        return
    try:
        actual = processes().get(pid)
        if actual is not None and actual[2] == birth:
            try:
                signal.pidfd_send_signal(descriptor, sig)
            except ProcessLookupError:
                pass  # The pinned process exited; a reused numeric PID is never signaled.
    finally:
        os.close(descriptor)

def stop(child, group):
    require(child.returncode is None, "session leader already reaped; stop unconfirmed")
    for sig in (signal.SIGTERM, signal.SIGKILL):
        until = time.monotonic()+5; sent = set()
        while time.monotonic() < until:
            members = owned_snapshot(processes(), group)
            running = {pid: row for pid, row in members.items() if row[3] != "Z"}
            if not running:
                break
            for pid, row in running.items():
                identity = (pid, row[2])
                if identity not in sent:
                    signal_identity(pid, row[2], sig); sent.add(identity)
            time.sleep(.1)
    members = owned_snapshot(processes(), group)
    require(not any(row[3] != "Z" for row in members.values()), "UNCONFIRMED_STOP live descendant")
    # Reap adopted zombies individually while preserving the reserved session ID.
    for pid, row in members.items():
        if pid != group and row[0] == os.getpid():
            os.waitpid(pid, os.WNOHANG)
    members = owned_snapshot(processes(), group)
    require(set(members) == {group}, "UNCONFIRMED_STOP descendant remains")
    child.wait(timeout=1)
    current = processes()
    require(not any(pid in current and current[pid][2] == birth for pid, birth in known.items()),
            "UNCONFIRMED_STOP original identity remains")

def finalize_io(record, selector, handles, child):
    """Close each reader and log independently; never hide a finalization failure."""
    errors = []
    try:
        selector.close()
    except BaseException as error:
        errors.append(error)
    streams = [] if child is None else [child.stdout, child.stderr]
    for stream in streams:
        if stream is not None:
            try:
                if not stream.closed: stream.close()
            except BaseException as error:
                errors.append(error)
    record["readers_closed"] = len(streams) == 2 and all(s is not None and s.closed for s in streams)
    for handle in handles:
        try:
            handle.close()
        except BaseException as error:
            errors.append(error)
    record["outputs_closed"] = len(handles) == 2 and all(handle.closed for handle in handles)
    for handle in handles:
        try:
            require(handle.closed, "log still open")
            data = Path(handle.name).read_bytes()
            record["logs"][Path(handle.name).name] = {"bytes": len(data), "sha256": hashlib.sha256(data).hexdigest()}
        except BaseException as error:
            errors.append(error)
    if errors:
        record["log_finalization_failure"] = error_details(errors[0])
        return errors[0]
    return None

java_plan = None
java_console_bytes = 0

def run(label, argv, seconds, cwd=None, absolute_deadline=None):
    global console_bytes, phase, supervisor_identity, java_console_bytes
    cwd = SOURCE if cwd is None else cwd
    phase = label + ":resource-admission"
    sample(); require(headroom() >= 512*MIB, "512 MiB admission headroom unavailable")
    if absolute_deadline is not None:
        require(time.monotonic() < absolute_deadline, "whole-step deadline exhausted before launch")
    known.clear(); ancestry.clear(); beginning = time.monotonic(); last_sample = beginning-2
    supervisor_identity = launch_identity(processes())
    record = {"label": label, "argv": argv, "cwd": str(cwd), "logs": {}, "reader_eof": {"stdout": False, "stderr": False}, "readers_closed": False, "outputs_closed": False}
    if label in ("jdk25-version", "jdk25-helper-compile"):
        record.update(primary_failure=None, stop_failure=None, log_finalization_failure=None)
    events.append(record)
    previous_mask = signal.pthread_sigmask(signal.SIG_BLOCK, {signal.SIGTERM, signal.SIGINT})
    child = None; selector = selectors.DefaultSelector(); handles = []
    try:
        child = subprocess.Popen(argv, cwd=cwd, env=ENV, start_new_session=True,
                                 preexec_fn=lambda: signal.pthread_sigmask(signal.SIG_SETMASK, previous_mask),
                                 stdout=subprocess.PIPE, stderr=subprocess.PIPE)
        group = child.pid; record["pid"] = group; record["group"] = group
        initial = processes(); leader = initial.get(group)
        require(leader and leader[0] == os.getpid() and leader[1] == group and leader[4] == group,
                "leader identity unavailable; no signaling permitted")
        known[group] = leader[2]; ancestry[group] = [os.getpid(), initial[os.getpid()][2]]
        record["leader_birth"] = leader[2]
        record["supervisor_identity"] = supervisor_identity
        if label in ("jdk25-version", "jdk25-helper-compile"):
            record["java_observed_exe"] = java_syntax.observe_process(group, java_plan)
        signal.pthread_sigmask(signal.SIG_SETMASK, previous_mask)
        phase = label + ":running"
        for name, stream in (("stdout", child.stdout), ("stderr", child.stderr)):
            path = BASE / "evidence" / f"{label}.{name}.log"
            handle = path.open("xb"); handles.append(handle)
            selector.register(stream, selectors.EVENT_READ, (handle, hashlib.sha256(), name))
        record["ownership_basis"] = "unreaped exclusive session leader; pidfd signaling; observed escaped ancestry"
        while selector.get_map() or peek_exit(child) is None:
            now = time.monotonic()
            require(now-beginning < seconds, f"{label} deadline exceeded")
            if absolute_deadline is not None:
                require(now < absolute_deadline, "whole-step deadline exceeded")
            owned_snapshot(processes(), group)
            if now-last_sample >= 2:
                sample(); last_sample = now
            for key, _ in selector.select(.2):
                chunk = os.read(key.fileobj.fileno(), 65536)
                handle, digest, name = key.data
                if not chunk:
                    record["reader_eof"][name] = True
                    record["logs"][name] = {"bytes": handle.tell(), "sha256": digest.hexdigest()}
                    selector.unregister(key.fileobj); key.fileobj.close(); continue
                require(allocated(BASE / "evidence")+len(chunk) < EVIDENCE-MIB,
                        "log cap reached; incomplete log is failure")
                require(console_bytes+len(chunk) <= 30*MIB, "console raw-log cap reached; incomplete is failure")
                if label in ("jdk25-version", "jdk25-helper-compile"):
                    require(java_console_bytes + len(chunk) <= 65536, "combined Java raw-log cap exceeded")
                    java_console_bytes += len(chunk)
                handle.write(chunk); handle.flush(); digest.update(chunk)
                sink = sys.stdout.buffer if name == "stdout" else sys.stderr.buffer
                sink.write(chunk); sink.flush(); console_bytes += len(chunk)
        record["exit"] = peek_exit(child)
        require(record["exit"] == 0, f"{label} failed")
    finally:
        primary_error = sys.exc_info()[1]
        if primary_error is not None:
            record["primary_failure"] = error_details(primary_error)
        signal.pthread_sigmask(signal.SIG_BLOCK, {signal.SIGTERM, signal.SIGINT})
        try:
            if child is not None:
                stop(child, child.pid); record["stop_confirmed"] = True
        except BaseException as error:
            record["stop_failure"] = error_details(error)
            if primary_error is None:
                raise
        finally:
            pending_error = sys.exc_info()[1] or primary_error
            try:
                record["elapsed"] = time.monotonic()-beginning
                io_error = finalize_io(record, selector, handles, child)
                record["observed_births"] = known.copy(); record["parent_births"] = ancestry.copy()
                if io_error is not None and pending_error is None:
                    raise io_error
            except BaseException as error:
                record["log_finalization_failure"] = error_details(error)
                if pending_error is None:
                    raise
            finally:
                signal.pthread_sigmask(signal.SIG_SETMASK, previous_mask)
    phase = label + ":post-sample"; sample()
    return None  # case evidence is read as raw bytes only after full closure

def bookend():
    def git(*args):
        return subprocess.check_output(["git", "--no-optional-locks", "-c", "core.fsmonitor=false",
                                        "-c", "core.hooksPath=/dev/null", *args], cwd=SOURCE, timeout=10)
    require(git("rev-parse", "HEAD").decode().strip() == COMMIT, "source commit mismatch")
    require(git("rev-parse", "HEAD^{tree}").decode().strip() == TREE, "source tree mismatch")
    require(not git("status", "--porcelain=v1", "--untracked-files=all"), "source dirty")
    manifest = json.loads(Path(__file__).with_name("source_inventory.json").read_bytes(), object_pairs_hook=unique_pairs)
    require(manifest["source"] == COMMIT and manifest["tree"] == TREE, "source inventory mismatch")
    expected_sha = {item["path"]: item["sha256"] for item in manifest["entries"]}
    require(len(expected_sha) == len(manifest["entries"]) == 1515, "source inventory count/duplicates")
    rows = git("ls-tree", "-rz", "HEAD").split(b"\0"); blobs = {}
    for row in filter(None, rows):
        metadata, name = row.split(b"\t", 1); mode, kind, oid = metadata.split()
        path = SOURCE / os.fsdecode(name)
        require(mode in (b"100644", b"100755") and kind == b"blob" and not path.is_symlink(),
                "unsupported source file kind")
        data = path.read_bytes()
        actual = hashlib.sha1(b"blob "+str(len(data)).encode()+b"\0"+data).hexdigest()
        require(actual == oid.decode(), "working source blob mismatch")
        decoded = os.fsdecode(name)
        require(decoded in expected_sha and hashlib.sha256(data).hexdigest() == expected_sha[decoded], "source SHA256 mismatch")
        blobs[decoded] = actual
    require(set(blobs) == set(expected_sha), "source inventory set mismatch")
    return blobs

def sanitize_build_environment(environment):
    """Remove inherited compiler and ring controls without recording values."""
    exact = {"RUSTFLAGS", "RUSTDOCFLAGS", "RUSTC", "RUSTDOC", "RUSTC_WRAPPER", "RUSTC_WORKSPACE_WRAPPER", "LD_PRELOAD", "LD_LIBRARY_PATH", "LD_AUDIT", "LD_DEBUG", "LD_DEBUG_OUTPUT", "CFLAGS", "CXXFLAGS", "CPPFLAGS", "LDFLAGS", "CPATH", "LIBRARY_PATH", "CC", "CXX", "AR", "RANLIB", "TARGET_CC", "TARGET_CXX", "TARGET_AR", "HOST_CC", "HOST_CXX", "HOST_AR", "CRATE_CC_NO_DEFAULTS", "CC_ENABLE_DEBUG_OUTPUT", "RING_PREGENERATE_ASM"}
    prefixes = ("CARGO_", "RUSTUP_", "CC_", "CXX_", "AR_", "RANLIB_", "CFLAGS_", "CXXFLAGS_", "RING_", "OPENSSL_", "SSL_", "IRONLEAF_")
    for key in list(environment):
        if key in exact or key.startswith(prefixes):
            environment.pop(key, None)

CIPHER_REQUIRED_CASES = ('owned::tests::cipher_buffer_reservation_is_bounded_and_initialized', 'owned::tests::reserved_cipher_buffers_keep_identity_and_wipe_on_close', 'owned::tests::plaintext_request_drains_before_one_key_and_raw_tail_migrates_once', 'owned::tests::every_key_split_and_fragmented_encrypted_tail_preserve_stream_offset', 'owned::tests::partial_tail_crypto_failure_and_malformed_plaintext_never_publish', 'owned::tests::encrypted_disconnect_includes_outer_prefix_and_zero_partial_writes_retain_bytes', 'owned::tests::diagnostic_segments_retain_partial_ciphertext_and_outbound_offset', 'owned::tests::diagnostic_crypto_failure_and_expiry_close_without_reusing_pair')
AUTH_REQUIRED_CASES = ('listener_session::tests::explicit_retirement_is_exact_one_shot_and_drop_cannot_retire_reused_slot', 'listener_session::tests::checked_retirement_borrow_failure_keeps_capacity_and_poison_is_sticky', 'listener_session::tests::checked_stale_retirement_never_changes_current_slot_or_nonce', 'listener_session::tests::retirement_identity_distinguishes_listener_domains_with_same_counters', 'listener_session::tests::explicit_close_failure_quarantine_survives_outer_lease_drop', 'socket::checked_terminal_tests::cipher_eof_and_write_fault_retain_transport_only_under_opt_in', 'socket::checked_terminal_tests::opt_in_does_not_change_budget_gate_or_legacy_prelude_cleanup')

def main():
    global SOURCE, BASE, phase, java_plan, ENV
    require(START <= time.monotonic() and time.monotonic() - START < 2340, "invalid or exhausted step start")
    deadline = START + 2340  # Reserve 60 seconds of the 40-minute step for settlement.
    native_started = None
    def bounded(label, argv, seconds, cwd=None):
        nonlocal native_started
        now = time.monotonic()
        cutoff, native_started = work_phase_deadline(START, now, label, native_started)
        remaining = min(deadline, cutoff) - now
        require(remaining > 0, "whole-step deadline exhausted")
        result = run(label, argv, min(seconds, remaining), cwd, absolute_deadline=min(deadline, cutoff))
        require(time.monotonic() < min(deadline, cutoff), "work group deadline exceeded during settlement")
        return result
    require(sys.platform == "linux", "Linux required")
    require(all(hasattr(os, n) for n in ("waitid", "WNOWAIT", "pidfd_open")) and hasattr(signal, "pidfd_send_signal"), "Linux pidfd/nonreaping APIs required")
    require(signal.getsignal(signal.SIGCHLD) != signal.SIG_IGN, "child auto-reaping unsupported")
    descriptor = os.pidfd_open(os.getpid(), 0); os.close(descriptor)
    SOURCE = Path(os.environ["SOURCE_DIR"]).resolve(strict=True)
    BASE = Path(os.environ["RUNNER_TEMP"]).resolve(strict=True) / "ironleaf-m2-fresh-cefb0a"
    require(not BASE.exists() and not BASE.is_symlink(), "fresh owned run path required")
    BASE.mkdir(mode=0o700); (BASE / "evidence").mkdir(mode=0o700); (BASE / "tmp").mkdir(mode=0o700)
    with (BASE / "owner.json").open("x") as handle:
        json.dump({"pid": os.getpid(), "source": COMMIT, "started": time.time()}, handle)
    require(ctypes.CDLL(None).prctl(36, 1, 0, 0, 0) == 0, "subreaper unavailable")
    tool = BASE / "rustup/toolchains/1.99.0-x86_64-unknown-linux-gnu/bin"
    # Preserve network/proxy configuration, but reject inherited Rust/Cargo build overrides.
    sanitize_build_environment(ENV)
    ENV.update(RUSTUP_HOME=str(BASE / "rustup"), CARGO_HOME=str(BASE / "cargo"), CARGO_TARGET_DIR=str(BASE / "target"), CARGO_BUILD_JOBS="1", CARGO_TERM_COLOR="never", RUST_TEST_THREADS="1", CARGO_INCREMENTAL="0", CARGO_PROFILE_DEV_DEBUG="0", CARGO_PROFILE_TEST_DEBUG="0", PYTHONDONTWRITEBYTECODE="1", RUSTUP_AUTO_INSTALL="0", STORAGE_OWNED=str(BASE), SOURCE_DIR=str(SOURCE), TMPDIR=str(BASE / "tmp"), TMP=str(BASE / "tmp"), TEMP=str(BASE / "tmp"))
    ENV["PATH"] = str(tool)+os.pathsep+ENV["PATH"]
    ENV["RUSTFLAGS"] = "-Dwarnings"
    phase = "source-bookend-before"; before = bookend(); after = None; verified = False; status = "FAIL"; failure = None; secondary_failures = []; provider = None; native_results = []; java_result = None; java_cleanup = None
    try:
        for path, expected in FILES.items():
            require(hashlib.sha256((SOURCE / path).read_bytes()).hexdigest() == expected, "affected SHA mismatch: " + path)
        bounded("supervision-models", [sys.executable, "-I", "-S", "-B", "-m", "unittest", "discover", "-v", "-s", str(Path(__file__).resolve().parent), "-p", "test_*_mock.py"], 60, BASE)
        model_records = [event for event in events if event.get("label") == "supervision-models"]
        require(len(model_records) == 1, "ambiguous synthetic phase")
        check_mock_evidence(BASE / "evidence" / "supervision-models.stderr.log", model_records[0])
        java_started = time.monotonic()
        phase = "jdk25-helper:preflight"
        java_plan = java_syntax.prepare(ENV, BASE)
        build_env = ENV
        try:
            ENV = java_plan["env"]
            for label, key, limit in (("jdk25-version", "version_argv", 10), ("jdk25-helper-compile", "compile_argv", 50)):
                remaining = 60 - (time.monotonic() - java_started)
                require(remaining > 0, "combined Java phase deadline exhausted")
                bounded(label, java_plan[key], min(limit, remaining), BASE)
                require(time.monotonic() - java_started < 60, "combined Java phase deadline exceeded")
                java_records = [e for e in events if e.get("label") == label]
                require(len(java_records) == 1, "Java phase ambiguity")
                raw_java = java_syntax.closed_logs(BASE, label, java_records[0])
                if label == "jdk25-version":
                    java_syntax.accept_version(raw_java["stdout"], raw_java["stderr"])
            phase = "jdk25-helper:metadata"
            java_result = java_syntax.finish(java_plan)
            java_cleanup = java_result["cleanup"]
            require(time.monotonic() - java_started < 60, "combined Java metadata deadline exceeded")
        finally:
            ENV = build_env
            if java_cleanup is None:
                java_primary = sys.exc_info()[1]
                try:
                    java_cleanup = java_syntax.cleanup(java_plan)
                except BaseException as cleanup_error:
                    if java_primary is None:
                        raise
                    secondary_failures.append(error_details(cleanup_error))
        launcher = shutil.which("rustup"); require(launcher, "existing rustup launcher required")
        ENV["STORAGE_RUSTUP_LAUNCHER"] = launcher
        bounded("bootstrap", ["bash", str(Path(__file__).with_name("bootstrap_storage693886.sh"))], 900, BASE)
        ENV["CARGO_NET_OFFLINE"] = "true"
        cargo = str(tool / "cargo")
        common = ["--manifest-path", str(SOURCE / "Cargo.toml")]
        locked = ["--locked", "--offline", "-j1"]
        bounded("integration-default-check", [cargo, "check", *common, "-p", "ironleaf-integration", "--lib", *locked], 600, BASE)
        bounded("integration-renderer-check", [cargo, "check", *common, "-p", "ironleaf-integration", "--lib", "--features", "shared-snapshot-renderer", *locked], 600, BASE)
        bounded("host-default-check", [cargo, "check", *common, "-p", "ironleaf-host", "--lib", *locked], 600, BASE)
        bounded("host-shared-check", [cargo, "check", *common, "-p", "ironleaf-host", "--lib", "--features", "shared-play", *locked], 600, BASE)
        require(ENV["TMPDIR"] == str(BASE / "tmp") and stat.S_ISDIR(os.lstat(BASE / "tmp").st_mode) and not (BASE / "tmp").is_symlink(), "owned temporary directory mismatch")
        bounded("affected-tests", [sys.executable, "-I", "-S", "-B", str(Path(__file__).with_name("focused_adapter.py")), cargo], 1200, BASE)
        records = [event for event in events if event.get("label") == "affected-tests"]
        require(len(records) == 1, "ambiguous affected-test phase")
        manifest = json.loads(Path(__file__).with_name("focused_cases.json").read_bytes())
        require(manifest["source"] == COMMIT and manifest["tree"] == TREE and len(manifest["cases"]) == 13, "affected case identity mismatch")
        accept_focused(phase_bytes(BASE / "evidence" / "affected-tests.stdout.log", records[0], "affected-tests", "stdout"), manifest["cases"])
        host_manifest = json.loads(Path(__file__).with_name("focused_host_storage_cases.json").read_bytes())
        require(host_manifest["source"] == COMMIT and host_manifest["tree"] == TREE and host_manifest["profile"] == "host-storage-v1" and len(host_manifest["cases"]) == 4, "host storage identity mismatch")
        bounded("host-storage-tests", [sys.executable, "-I", "-S", "-B", str(Path(__file__).with_name("focused_adapter.py")), cargo, "host-storage-v1"], 180, BASE)
        host_records = [e for e in events if e.get("label") == "host-storage-tests"]
        require(len(host_records) == 1, "host storage phase ambiguity")
        accept_focused(phase_bytes(BASE / "evidence/host-storage-tests.stdout.log", host_records[0], "host-storage-tests", "stdout"), host_manifest["cases"], profile="host-storage-v1")
        for label, manifest_path, package, required in (("cipher-default-lib-tests", "scratch/cipher-cutover-candidate/Cargo.toml", "ironleaf-cipher-cutover-candidate", CIPHER_REQUIRED_CASES), ("auth-default-lib-tests", "scratch/auth-admission-candidate/Cargo.toml", "ironleaf-auth-admission-candidate", AUTH_REQUIRED_CASES)):
            bounded(label, [cargo, "test", "--manifest-path", str(SOURCE / manifest_path), "-p", package, "--lib", "--locked", "--offline", "-j1"], 180, BASE)
            scratch_records = [e for e in events if e.get("label") == label]
            require(len(scratch_records) == 1, "scratch suite phase ambiguity")
            scratch_records[0]["full_suite"] = accept_scratch_suite(phase_bytes(BASE / "evidence" / (label + ".stdout.log"), scratch_records[0], label, "stdout"), required)
        packages = ["-p", "ironleaf-integration", "-p", "ironleaf-host"]
        bounded("affected-clippy", [cargo, "clippy", *common, *packages, "--all-targets", "--features", "ironleaf-integration/shared-snapshot-renderer,ironleaf-host/shared-play", *locked, "--", "-D", "warnings"], 900, BASE)
        bounded("affected-format", [cargo, "fmt", *common, *packages, "-p", "ironleaf-playtest-host", "--", "--check"], 120, BASE)
        auth = ["--manifest-path", str(SOURCE / "scratch/auth-admission-candidate/Cargo.toml")]
        bounded("auth-clippy", [cargo, "clippy", *auth, "--all-targets", *locked, "--", "-D", "warnings"], 600, BASE)
        bounded("auth-format", [cargo, "fmt", *auth, "--", "--check"], 120, BASE)
        cipher = ["--manifest-path", str(SOURCE / "scratch/cipher-cutover-candidate/Cargo.toml")]
        bounded("cipher-clippy", [cargo, "clippy", *cipher, "--lib", *locked, "--", "-D", "warnings"], 180, BASE)
        bounded("cipher-format", [cargo, "fmt", *cipher, "--", "--check"], 30, BASE)
        full_tests = (
            ("full-workspace-tests", [cargo, "test", *common, "--workspace", "--all-targets", *locked], 300, False),
            ("full-workspace-doctests", [cargo, "test", *common, "--workspace", "--doc", *locked], 60, True),
            ("full-renderer-tests", [cargo, "test", *common, "-p", "ironleaf-integration", "--lib", "--features", "shared-snapshot-renderer", *locked], 90, False),
        )
        for label, argv, seconds, doctests in full_tests:
            bounded(label, argv, seconds, BASE)
            records = [event for event in events if event.get("label") == label]
            require(len(records) == 1, "ambiguous full suite phase")
            records[0]["full_suite"] = accept_full_suite(
                phase_bytes(BASE / "evidence" / (label + ".stdout.log"), records[0], label, "stdout"),
                doctests=doctests)
            print("IRONLEAF_FULL_SUITE_V1 " + canonical(dict(label=label, **records[0]["full_suite"])), flush=True)
        bounded("full-workspace-clippy", [cargo, "clippy", *common, "--workspace", "--all-targets", *locked, "--", "-D", "warnings"], 150, BASE)
        bounded("full-workspace-format", [cargo, "fmt", *common, "--all", "--", "--check"], 15, BASE)
        bounded("full-workspace-release-build", [cargo, "build", *common, "--workspace", "--release", *locked], 250, BASE)
        for label, argument in (("native-build", "build"), ("native-install", "install")):
            bounded(label, ["bash", str(Path(__file__).with_name("bootstrap_openssl359.sh")), argument], 900, BASE)
        native_manifest = cases_manifest()
        phase = "native-install:provider-seal"
        provider = seal_provider(BASE)
        emit_raw("provider", "json", (canonical(provider) + "\n").encode("ascii"))
        prefix = BASE / "openssl"
        ENV.update(IRONLEAF_OPENSSL_359_PREFIX=str(prefix), OPENSSL_DIR=str(prefix), OPENSSL_NO_VENDOR="1", LD_LIBRARY_PATH=str(prefix / "lib"), OPENSSL_CONF="/dev/null", OPENSSL_MODULES=str(prefix / "lib/ossl-modules"))
        ENV["RUSTFLAGS"] = "-C link-arg=-Wl,-rpath," + str(prefix / "lib")
        cargo = str(tool / "cargo")
        bounded("native-typecheck", [cargo, "check", "--manifest-path", str(SOURCE / "Cargo.toml"), "-p", "ironleaf-playtest-host", "--lib", "--bins", "--features", "native-http,guarded-launch,outer-controller", "--locked", "--offline", "-j1"], 1200, BASE)
        storage_manifest = json.loads(Path(__file__).with_name("focused_storage_cases.json").read_bytes())
        require(set(storage_manifest) == {"profile", "source", "tree", "cases"} and
                storage_manifest["source"] == COMMIT and storage_manifest["tree"] == TREE and
                storage_manifest["profile"] == "native-storage-v1" and len(storage_manifest["cases"]) == 48,
                "native storage case identity mismatch")
        bounded("native-storage-tests", [sys.executable, "-I", "-S", "-B", str(Path(__file__).with_name("focused_adapter.py")), cargo, "native-storage-v1"], 300, BASE)
        native_records = [event for event in events if event.get("label") == "native-storage-tests"]
        require(len(native_records) == 1, "ambiguous native storage phase")
        accept_focused(phase_bytes(BASE / "evidence" / "native-storage-tests.stdout.log", native_records[0], "native-storage-tests", "stdout"), storage_manifest["cases"], profile="native-storage-v1")
        adapter = str(Path(__file__).with_name("native_adapter.py"))
        for label, domain, seconds in (("native-fixed-fixture", "fixture", 90), ("native-fixed-workload", "workload", 150)):
            bounded(label, [sys.executable, "-I", "-S", "-B", adapter, cargo, domain], seconds, BASE)
            records = [e for e in events if e.get("label") == label]
            require(len(records) == 1, "native domain phase ambiguity")
            raw = phase_bytes(BASE / "evidence" / (label + ".stdout.log"), records[0], label, "stdout")
            result = accept_native_domain(raw, [r for r in native_manifest["cases"] if r["domain"] == domain], provider, COMMIT, TREE, SOURCE, BASE)
            native_results.append(result)
            print("IRONLEAF_NATIVE_ACCEPTED_V1 " + canonical(result), flush=True)
        require(native_results[0]["processes"][0] != native_results[1]["processes"][0], "native fixture process reused")
        bounded("entry-native-release-build", [sys.executable, "-I", "-S", "-B", adapter, cargo, "entry"], 300, BASE)
        entry_records = [e for e in events if e.get("label") == "entry-native-release-build"]
        require(len(entry_records) == 1, "entry phase ambiguity")
        raw = phase_bytes(BASE / "evidence/entry-native-release-build.stdout.log", entry_records[0], "entry-native-release-build", "stdout")
        native_results.append(accept_native_entry(raw, native_manifest["entry"], COMMIT, BASE, TREE, SOURCE))
        require(check_provider(BASE) == provider, "native provider drift")
        # Mandatory LAST gate: known native dead-code/layout findings still fail.
        bounded("strict-native-feature-clippy", [cargo, "clippy", "--manifest-path", str(SOURCE / "Cargo.toml"), "-p", "ironleaf-playtest-host", "--lib", "--bins", "--tests", "--features", "native-http,guarded-launch,outer-controller", "--locked", "--offline", "-j1", "--", "-D", "warnings"], 300, BASE)
        status = "PASS"
    except BaseException as error:
        failure = error_details(error); raise
    finally:
        try:
            phase = "source-bookend-after"; after = bookend(); require(after == before, "source bookend changed")
            if provider is not None: require(check_provider(BASE) == provider, "final provider bookend changed")
            for path, expected in FILES.items():
                require(hashlib.sha256((SOURCE / path).read_bytes()).hexdigest() == expected, "affected SHA drift: " + path)
            verified = True; sample()
        except BaseException as error:
            status = "FAIL"
            if failure is None: failure = error_details(error)
            else: secondary_failures.append(error_details(error))
        finally:
            emit_result({"status": status, "failure": failure, "source": COMMIT, "tree": TREE, "secondary_failures": secondary_failures, "source_blobs": before, "source_before_sha256": inventory_digest(before), "source_after_sha256": inventory_digest(after), "source_before_count": len(before), "source_after_count": len(after) if after is not None else None, "source_bookend_passed": verified, "events": events, "console_raw_bytes": console_bytes, "native_results": native_results, "provider": provider, "java_syntax": java_result, "java_cleanup": java_cleanup, "java_raw_bytes": java_console_bytes, "scope": "controlled entry 13 exact synthetic tests (host12 shared-play, playtest-host1 default); source candidate expectations are not reference qualification, full workspace default all-target tests/doctests/strict lint/format/release build, integration renderer full lib tests, retained affected/auth gates and native library/binary typecheck, host4 plus whole cipher/auth default LIB tests and48 exact focused component cases (42 playtest-host LIB/native-http +1 integration LIB/default +3 guarded-launch LIB +2 binary unit cases), two source-bound offline native crypto domains and entry release compile/readelf ONLY and mandatory strict native-feature Clippy LAST; ignored actual-native/loopback tests remain excluded; the fatal-containment child is invoked only by the two bounded parent tests, not counted as a selected PASS; Java25 syntax/API compile only (no helper execution), no authenticated session, upstream OpenSSL tests, live client, deployment or parity qualification", "limits": "sampled observations; GitHub job VM teardown is final isolation"}, save=True)

if __name__ == "__main__":
    signal.signal(signal.SIGTERM, lambda *_: (_ for _ in ()).throw(RuntimeError("job termination")))
    token = os.urandom(24).hex(); print(f"::stop-commands::{token}", flush=True)
    try:
        main()
        if not qualification_passed: sys.exit(1)
    except BaseException as error:
        if not result_emitted:
            try: emit_result({"status": "FAIL", "failure": error_details(error), "source": COMMIT, "tree": TREE, "events": events, "console_raw_bytes": console_bytes})
            except RuntimeError: pass
        sys.exit(1)
    finally: print(f"\n::{token}::", flush=True)
