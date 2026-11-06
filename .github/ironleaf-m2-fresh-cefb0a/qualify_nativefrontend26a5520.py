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
from receipt_logic import canonical, encode_settlement, inventory_digest, unique_pairs
from supervisor_case_gate import phase_bytes, check_mock_evidence
from batch_gate import accept_batches
from log_acceptance import accept

COMMIT = "aa256adddf7ddc987ffdc1b7733c26487adbc367"
TREE = "ec6197b7658ddd89a18e968fc8ab353bf47f5606"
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
FILES = {'Cargo.lock': 'a6e77dc4e28e81375ba5a0ef4bf223d17a2ab53d6ca6f4d92dc142d5519758b1', 'Cargo.toml': '168fb350bc36c38e5f15b6d56025ef02a9fb779ef2959455f3a2a836544caba4', 'crates/ironleaf-host/Cargo.toml': '65d18319bc7ea6b613abfdc9ed90c414f3d10a9c56cb949065b2fe996950a2b1', 'crates/ironleaf-host/src/candidate_bootstrap.rs': '0adb5734609e40a9f037301f53c5ad0f7c3598a9c1fd931dfaf5a8104fb0f8e2', 'crates/ironleaf-host/src/collect_cursor_tests.rs': '685f74028e0aaf7e472f4bb594557ac1893595822623688fc37b65b92c3b7d55', 'crates/ironleaf-host/src/configuration_digest_guard_tests.rs': '56ba98ac2451c26bdeb2c146ee10cb149002d844a975e5a8d344da2abe6ba591', 'crates/ironleaf-host/src/controlled_menu_binding.rs': '4a1b48d93b2c0ef320c33babfd28767ee033b5befc3f0f6bd2403b31ae3e0269', 'crates/ironleaf-host/src/diagnostic_connection.rs': 'bf1b984d60016c06153feae0416d8a9fd6a60e8686d9510c97696cf865d9c55c', 'crates/ironleaf-host/src/gameplay_slice.rs': '7024ee9b9126d50bed38423c255dda84a8830d112df662224038d5042da52915', 'crates/ironleaf-host/src/hand_swap_tests.rs': 'e0ad1b6c80a60292a315d65339dc76568c3c285ee95f18d4aa6a694f8cf04119', 'crates/ironleaf-host/src/held_item_placement_tests.rs': '95cce4fac7c2056ca031c75341948778f30c2695f6f6aa872121fa1a68bb5c89', 'crates/ironleaf-host/src/motion_checkpoint.rs': '59ed0912149a85c40cd3f0d9d677fe3548a35087cb181485fe60be7ae84a9552', 'crates/ironleaf-host/src/motion_controller_tests.rs': '31c8c4cd4c45c715be9cfd4ce1e8ade2a39bae5c7f4a4394a93208257c4d0664', 'crates/ironleaf-host/src/motion_transaction.rs': '2f181283de80c0848f0df76629922be4fe975cf8b1a585261286470233e1aac6', 'crates/ironleaf-host/src/railway60_tests.rs': 'dd8758c5ea74f177687085e79d203829ddd3164efdbe17c69e3cad7a7189e223', 'crates/ironleaf-host/src/resource_client_controller_tests.rs': 'b885c6ffe402d17976e8691f0a1adb93ba88a83057c81c54323c44b124f07ee9', 'crates/ironleaf-host/src/resource_controller_tests.rs': '7ef1da7588f9f0ead4158cbb1326da175cc1d87eef34ca261c8f69cee8e91c0f', 'crates/ironleaf-host/src/resource_delayed_controller_tests.rs': '7eb3b755a170e521b22cc7ee3575c57e8dcc7d2b547c082d5e2f0c8c9ec7e632', 'crates/ironleaf-host/src/resource_gameplay.rs': '83d3527b53885c2795e7c7a4fdaad0175b4ce7244a32c3d44bcf6206b4779224', 'crates/ironleaf-host/src/resource_stack_capacity_tests.rs': '392375991c1e0e281349c5935980b3f22977631428fb488b329e198eaf10b2c0', 'crates/ironleaf-host/src/session_authority.rs': '028e7db22678786aad9c9033b1de58e65b89e6b208158cc52625f02a88e30215', 'crates/ironleaf-host/src/slice.rs': '58b674958b0818e98040e824458d834e32aaccb13d4822ee74fe22278e055f61', 'crates/ironleaf-host/src/survival_projection.rs': 'fa9b25efdc4637635d35627f16775d1af3bf5e3b22b294992d0bfe94da0958de', 'crates/ironleaf-host/src/voluntary_drop_tests.rs': 'c79ca15d68d323428cb07d0c99dfda2502ce68cb24b05dd9d890fd2864dc0c26', 'crates/ironleaf-host/tests/controlled_actions.rs': '281f40e2c70979ca5115b5347b863840e99cad6ea82e86a8127db2ee64ecd7c6', 'crates/ironleaf-host/tests/controlled_bound_menu_content.rs': '509803fd6819f90834c40f696cb568a9c76bcbb098b3710335ecb5791a55b0cb', 'crates/ironleaf-host/tests/controlled_menu_binding.rs': 'bd94eb717128e0654e2194da6969314088a0f4c06951cd11e9be6464a719c3cb', 'crates/ironleaf-host/tests/controlled_menu_content.rs': '202dbff3ee86dfcdec79483a80223c23c1fa09b98609e43557d7361ce1cd49d6', 'crates/ironleaf-host/tests/controlled_menu_projection.rs': 'd71605c38f1af2c58bee04f12b8e8c8238f3dc8ab9a9732302834bcc1fdd04c8', 'crates/ironleaf-host/tests/controlled_slice.rs': '4c34eae55ffc58de992c0f86ed99c9c7284992dbba722f1f6d5573005b461a21', 'crates/ironleaf-host/tests/diagnostic_connection.rs': 'b725dba7595cf03c23786dacd114281768c559f711bf7577ff4430d99840500c', 'crates/ironleaf-host/tests/survival_projection.rs': '882beb54dc37f850df4fcc935808dd87cdbc664c0ec2d95f7723f34da6508dca', 'crates/ironleaf-integration/Cargo.toml': 'af881c4f1d82b3c8966e80eca64503e29e737d360bb7f760fb16709d7626fed9', 'crates/ironleaf-integration/src/action_tracking.rs': '5622ef2e42e0b94ce63172e8a0f155a696d1bcc8bb4ea52edde4526da3ddcf73', 'crates/ironleaf-integration/src/bindings.rs': '2cf5f1446cdd94713005129a3c137e5ee35944eb66bb9a5e163cfa10f9d577ea', 'crates/ironleaf-integration/src/controlled_menu_binding.rs': '3f4377343e485474f7573d032f0d1febb197991ff3cc5f5334fbb415cffd35fe', 'crates/ironleaf-integration/src/controlled_mining_policy.rs': '4f1640292dca1691ad7ac09065d3eea6c235d7d8b894c98b06285ca348e9a355', 'crates/ironleaf-integration/src/lib.rs': 'e6be54d5a1e058e8a4de7a5e2f5902f48ec60f8cb4bb697bbc11c786325e3553', 'crates/ironleaf-integration/src/motion_checkpoint.rs': '1ec7235f95aaaf176e5a4eee27ada94f5e8b5c17f2dd4f5cd7fef46b4fc4363f', 'crates/ironleaf-integration/src/peer_inventory.rs': '047d78808ac59ac20dbbbdf46ebd43a4990bc8febac320a29c55cfbd892f5567', 'crates/ironleaf-integration/src/peer_inventory_controlled.rs': '3caff63fe9d12ddb42913aae51c4120466fdcc4e4efed89e3c89f72ef5be1e81', 'crates/ironleaf-integration/src/peer_inventory_controlled_fault_tests.rs': 'c0db50ae603892ef79b160940440aa8241b1801f6e48d9231609ba0cf4ae00c9', 'crates/ironleaf-integration/src/peer_inventory_drop.rs': 'b3c159ae5dd24a664ef8a73cb6ec4730fef3fa8d0dd8068cc6fbd1a8cc5b9fe7', 'crates/ironleaf-integration/src/peer_inventory_history_tests.rs': 'ba412d943463c3efabce9a9a2c2cd3d450f6b4a1766d44623d3b4f83a2e632f8', 'crates/ironleaf-integration/src/peer_inventory_shared.rs': 'bb1f07902a9030be81c1e4e67b3bbb7e4636694db23b6f204e0e3aee7dac9799', 'crates/ironleaf-integration/src/peer_publication.rs': 'd8c2fabb1bc6bad793f8ba0f319830282ab2a8714f82676fc84224229b10c7ec', 'crates/ironleaf-integration/src/shared_alpha_owner.rs': '7d3cffdff99fb33ba9320f650fb4c5f712d54ef77f09d04286ecf505d8f125e2', 'crates/ironleaf-integration/src/shared_alpha_peer_tests.rs': 'd4817ffec714660188ca22d997dcbebd04d026782c35e26c6fd0e30dbb085187', 'crates/ironleaf-integration/src/shared_association.rs': '2317d89ac5f49c527e378f37b249f67690d8abec729d2f01e88077ead0323f71', 'crates/ironleaf-integration/src/shared_fresh_initializer.rs': '65533c1d4c793164868faec9051d87918ab1001d395ae56c39098b1029cbb07d', 'crates/ironleaf-integration/src/shared_fresh_yard.rs': '114910ad3ee5b807c6682c8b295b3bd7b280782e1728e8aad860521360d13335', 'crates/ironleaf-integration/src/shared_model_api.rs': '7307035ff6315135b2671f991f2e6e8b614c76429c27e2cce4bbf4e9849db235', 'crates/ironleaf-integration/src/shared_peer_profile.rs': '183f31978177b1e9edc520b938ab3306453a52114c75e5840a2ed80d169d79a9', 'crates/ironleaf-integration/src/survival_projection.rs': 'cf3123f1c846a9b99d623ea98fdab180180982d4047085577a2f03a9469a869c', 'crates/ironleaf-integration/tests/peer_publication_staged.rs': '0d17c5262cc5ce686407a86291d781c9020927c0957edcbd7bac9cb100999846', 'crates/ironleaf-integration/tests/shared_fresh_yard.rs': 'b5fc04b0fbbb03ca6bd1b0c58fa036bfe1c57ded793267e7f86f189495d175a9', 'crates/ironleaf-java/Cargo.toml': '027d4643364fa0a20d7baa51988cb706ff9b987b4649b322edb5c6ddb83e4cc6', 'crates/ironleaf-java/src/configuration_digest.rs': '236505442185f16142dc08084677f38411f4f35bb4bb8e361b15f3623f0e939f', 'crates/ironleaf-java/src/configuration_exchange.rs': '7e70dfd5636529d977aaf6dce01dad0400164113ed95e9b240741e328116ff25', 'crates/ironleaf-java/src/lib.rs': '982d6e5ce1fa7e6bb60a1349d4ac9766d5662efe0db5f221d16da04c10b4d26a', 'crates/ironleaf-playtest-host/src/controlled_connection_tests.rs': 'a0785db44450d4f555ace2b9d7c8ea2a801853818e9126b9403d48629cf1e8de', 'crates/ironleaf-playtest-host/src/session_pipeline.rs': '8506c6b29086e74fe164cd5722162bfb312b3d65b81cf0f213e0e59790836920', 'crates/ironleaf-playtest-host/src/survival_session.rs': '4fb1100f5a5e8643122ee6234675f45545d673e328c99441ffa921d85bafd2c6', 'crates/ironleaf-storage/src/host.rs': '5a77e1e4a75a994d5c9c0d831fd5361e542d32c38e52955ec256719cee575231', 'crates/ironleaf-storage/src/host/checkpoint_io.rs': '625411ce1f9bb47c0845944c31dad262f2591b8db85a2735092bf2c10d61725a', 'crates/ironleaf-storage/src/host/shared_alpha.rs': 'dcd6b1d769fd466faef5779b138fb4e00eb1e429f8c827df1ba0f3c93ca1af9f', 'crates/ironleaf-storage/tests/shared_alpha_host.rs': '9ce5f0a10c760bbf3c9995a88c3e6c5df36b0c438035e7f3e937892a9f5a63b1', 'scratch/auth-admission-candidate/Cargo.lock': '15f895962e3dc85365d58b1af714cf59422883f7ff6372629d34afbae40f61cb', 'scratch/auth-admission-candidate/Cargo.toml': 'e6d81e762e61e5b0f2db68d3f847bdd1a1567e65433622cdedf7e93aa5121392', 'crates/ironleaf-host/src/controlled_bootstrap_custody_tests.rs': '8f9fa0b4cfa963a2d397f6d50cbba28c8d017358d6b28b276931a3bc63fdb7ce', 'crates/ironleaf-playtest-host/src/controlled_resident_loop.rs': 'af124b0ba57d2b21c406b17f4eb0fa45b76934d59791665540d65e4eb8f74959', 'crates/ironleaf-playtest-host/src/launch.rs': 'f82f4f33aa3102276c755d6edfe5f8cb47d731c92f5521211e66bfcf086bb02f', 'crates/ironleaf-playtest-host/src/native_output_custody.rs': '2939a57df2a19cf04ff320f1138b95e2d99eca917a6a1a600cd75f66fe62368f', 'crates/ironleaf-playtest-host/src/resident_arm_custody_tests.rs': '6595e4b2ac3c02545351367488895551f6108fd70733122a2d3fac556cfe6e63', 'crates/ironleaf-playtest-host/src/session_loop.rs': 'b466ddc95767a4751d1cef9482f175ea82f22a963e678963b5ef9173930a4186'}
TESTS = ("two_actor_cursor_table_and_wear_roundtrip", "custody_tamper_and_cross_type_offsets_refuse", "malformed_truncated_and_wrong_version_refuse", "ground_once_and_owner_associations_are_validated", "late_ground_corruption_and_table_owner_encoding_are_refused", "typed_and_encoded_tamper_refuse_without_cross_type_offsets", "explicit_world_and_profile_binding_is_required_without_mutating_input")
def error_details(error):
    return {"type": type(error).__name__, "filename": getattr(error, "filename", None),
            "phase": phase, "message": str(error)[:1024]}

def emit_result(result, save=False):
    global result_emitted, qualification_passed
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

def run(label, argv, seconds, cwd=None, absolute_deadline=None):
    global console_bytes, phase, supervisor_identity
    cwd = SOURCE if cwd is None else cwd
    phase = label + ":resource-admission"
    sample(); require(headroom() >= 512*MIB, "512 MiB admission headroom unavailable")
    if absolute_deadline is not None:
        require(time.monotonic() < absolute_deadline, "whole-step deadline exhausted before launch")
    known.clear(); ancestry.clear(); beginning = time.monotonic(); last_sample = beginning-2
    supervisor_identity = launch_identity(processes())
    record = {"label": label, "argv": argv, "cwd": str(cwd), "logs": {}, "reader_eof": {"stdout": False, "stderr": False}, "readers_closed": False, "outputs_closed": False}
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
    rows = git("ls-tree", "-rz", "HEAD").split(b"\0"); blobs = {}
    for row in filter(None, rows):
        metadata, name = row.split(b"\t", 1); mode, kind, oid = metadata.split()
        path = SOURCE / os.fsdecode(name)
        require(mode in (b"100644", b"100755") and kind == b"blob" and not path.is_symlink(),
                "unsupported source file kind")
        data = path.read_bytes()
        actual = hashlib.sha1(b"blob "+str(len(data)).encode()+b"\0"+data).hexdigest()
        require(actual == oid.decode(), "working source blob mismatch")
        blobs[os.fsdecode(name)] = actual
    return blobs

def sanitize_build_environment(environment):
    """Remove inherited compiler and ring controls without recording values."""
    exact = {"RUSTFLAGS", "RUSTDOCFLAGS", "RUSTC", "RUSTDOC", "RUSTC_WRAPPER", "RUSTC_WORKSPACE_WRAPPER", "LD_PRELOAD", "LD_LIBRARY_PATH", "CFLAGS", "CXXFLAGS", "CPPFLAGS", "LDFLAGS", "CPATH", "LIBRARY_PATH", "CC", "CXX", "AR", "RANLIB", "TARGET_CC", "TARGET_CXX", "TARGET_AR", "HOST_CC", "HOST_CXX", "HOST_AR", "CRATE_CC_NO_DEFAULTS", "CC_ENABLE_DEBUG_OUTPUT", "RING_PREGENERATE_ASM"}
    prefixes = ("CARGO_", "RUSTUP_", "CC_", "CXX_", "AR_", "RANLIB_", "CFLAGS_", "CXXFLAGS_", "RING_", "OPENSSL_", "SSL_", "IRONLEAF_")
    for key in list(environment):
        if key in exact or key.startswith(prefixes):
            environment.pop(key, None)

def main():
    global SOURCE, BASE, phase
    require(START <= time.monotonic() and time.monotonic() - START < 2340, "invalid or exhausted step start")
    deadline = START + 2340  # Reserve 60 seconds of the 40-minute step for settlement.
    def bounded(label, argv, seconds, cwd=None):
        remaining = deadline - time.monotonic()
        require(remaining > 0, "whole-step deadline exhausted")
        result = run(label, argv, min(seconds, remaining), cwd, absolute_deadline=deadline)
        require(time.monotonic() < deadline, "whole-step deadline exceeded during settlement")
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
    ENV.update(RUSTUP_HOME=str(BASE / "rustup"), CARGO_HOME=str(BASE / "cargo"), CARGO_TARGET_DIR=str(BASE / "target"), CARGO_BUILD_JOBS="1", RUST_TEST_THREADS="1", CARGO_INCREMENTAL="0", CARGO_PROFILE_DEV_DEBUG="0", CARGO_PROFILE_TEST_DEBUG="0", PYTHONDONTWRITEBYTECODE="1", RUSTUP_AUTO_INSTALL="0", STORAGE_OWNED=str(BASE), SOURCE_DIR=str(SOURCE), TMPDIR=str(BASE / "tmp"), TMP=str(BASE / "tmp"), TEMP=str(BASE / "tmp"))
    ENV["PATH"] = str(tool)+os.pathsep+ENV["PATH"]
    ENV["RUSTFLAGS"] = "-Dwarnings"
    phase = "source-bookend-before"; before = bookend(); after = None; verified = False; status = "FAIL"; failure = None; secondary_failures = []
    try:
        for path, expected in FILES.items():
            require(hashlib.sha256((SOURCE / path).read_bytes()).hexdigest() == expected, "affected SHA mismatch: " + path)
        bounded("supervision-models", [sys.executable, "-I", "-S", "-B", "-m", "unittest", "discover", "-v", "-s", str(Path(__file__).resolve().parent), "-p", "test_*_mock.py"], 60, BASE)
        model_records = [event for event in events if event.get("label") == "supervision-models"]
        require(len(model_records) == 1, "ambiguous synthetic phase")
        check_mock_evidence(BASE / "evidence" / "supervision-models.stderr.log", model_records[0])
        launcher = shutil.which("rustup"); require(launcher, "existing rustup launcher required")
        ENV["STORAGE_RUSTUP_LAUNCHER"] = launcher
        bounded("bootstrap", ["bash", str(Path(__file__).with_name("bootstrap_storage693886.sh"))], 900, BASE)
        ENV["CARGO_NET_OFFLINE"] = "true"
        for label, argument in (("native-build", "build"), ("native-upstream-test", "test"), ("native-install", "install")):
            bounded(label, ["bash", str(Path(__file__).with_name("bootstrap_openssl359.sh")), argument], 900, BASE)
        prefix = BASE / "openssl"
        ENV.update(IRONLEAF_OPENSSL_359_PREFIX=str(prefix), OPENSSL_DIR=str(prefix), OPENSSL_NO_VENDOR="1", LD_LIBRARY_PATH=str(prefix / "lib"), OPENSSL_CONF="/dev/null", OPENSSL_MODULES=str(prefix / "lib/ossl-modules"))
        ENV["RUSTFLAGS"] = "-Dwarnings -C link-arg=-Wl,-rpath," + str(prefix / "lib")
        cargo = str(tool / "cargo"); flags = ["--locked", "--offline", "-j1"]; started = time.monotonic()
        checks = [
            ("native-provider", ["test", "--manifest-path", str(SOURCE / "scratch/native-offline-candidate/Cargo.toml"), "--features", "native", "--lib", *flags, "ffi::tests::qualified_native_worker_pairs_and_retained_cfb8_fixture", "--", "--exact", "--test-threads=1"]),
            ("feature-tests", ["test", "-p", "ironleaf-playtest-host", "--features", "railway-playtest", "--lib", *flags, "railway_playtest::tests::", "--", "--test-threads=1"]),
            ("allocator-tests", ["test", "-p", "ironleaf-playtest-host", "--features", "native-http", "--lib", *flags, "session_pipeline::connection_generation_tests::", "--", "--test-threads=1"]),
            ("custody-native", ["test", "-p", "ironleaf-playtest-host", "--features", "native-http", "--lib", *flags, "session_pipeline::native_output_custody::tests::", "--", "--test-threads=1"]),
            ("custody-arm", ["test", "-p", "ironleaf-playtest-host", "--features", "native-http", "--lib", *flags, "survival_session::connection_authority::resident_arm_custody_tests::", "--", "--test-threads=1"]),
            ("custody-ack", ["test", "-p", "ironleaf-playtest-host", "--features", "native-http", "--lib", *flags, "session_pipeline::tests::dropping_borrowed_partial_ack_future_retains_transfer_owner", "--", "--exact", "--test-threads=1"]),
            ("native-clippy", ["clippy", "-p", "ironleaf-playtest-host", "--features", "railway-playtest", "--all-targets", *flags, "--", "-D", "warnings"]),
            ("native-release", ["build", "--release", "--target", "x86_64-unknown-linux-gnu", "-p", "ironleaf-playtest-host", "--features", "railway-playtest", "--bin", "ironleaf-railway-playtest", *flags]),
        ]
        for label, args in checks:
            remaining = 1320-(time.monotonic()-started); require(remaining > 0, "aggregate deadline exhausted")
            command = [cargo, *args]
            if label in ("native-provider", "feature-tests", "allocator-tests", "custody-native", "custody-arm", "custody-ack"):
                command = [sys.executable, "-I", "-S", "-B", str(Path(__file__).with_name("cargo_adapter.py")), *command]
            bounded(label, command, min(1200, remaining))
            if label in ("native-provider", "feature-tests", "allocator-tests", "custody-native", "custody-arm", "custody-ack"):
                records = [event for event in events if event.get("label") == label]
                require(len(records) == 1, "ambiguous test phase")
                expected = {"ironleaf_native_offline_candidate": ["ffi::tests::qualified_native_worker_pairs_and_retained_cfb8_fixture"]} if label == "native-provider" else {"ironleaf_playtest_host": ["railway_playtest::tests::terminal_epoch_cannot_start_a_mutation_capable_session", "railway_playtest::tests::login_peek_preserves_entire_same_socket_handshake_hello_and_tail", "railway_playtest::tests::status_round_trip_and_expired_initial_deadline_without_native_or_http"]}
                if label == "allocator-tests":
                    expected = {"ironleaf_playtest_host": ["session_pipeline::connection_generation_tests::generation_never_wraps_or_reuses_after_exhaustion", "session_pipeline::connection_generation_tests::concurrent_allocations_are_distinct"]}
                if label == "custody-native":
                    expected = {"ironleaf_playtest_host": ["session_pipeline::native_output_custody::tests::" + n for n in ("terminal_take_retains_unknown_and_checks_exact_generation", "pending_and_mismatched_offer_do_not_advance", "borrow_conflict_is_sticky_and_preserves_terminal_unknown", "ambiguous_outcomes_cannot_be_replayed_or_restaged")]}
                if label == "custody-arm":
                    expected = {"ironleaf_playtest_host": ["survival_session::connection_authority::resident_arm_custody_tests::" + n for n in ("early_arm_refusals_retain_original_reserved_attempt", "attached_check_refusal_retains_real_authority_and_arm", "wrong_pointer_and_failed_attach_keep_exact_arm", "successful_attachment_uses_same_arm_and_real_mutation_guard")]}
                if label == "custody-ack":
                    expected = {"ironleaf_playtest_host": ["session_pipeline::tests::dropping_borrowed_partial_ack_future_retains_transfer_owner"]}
                accept(phase_bytes(BASE / "evidence" / (label + ".stdout.log"), records[0], label, "stdout"), expected, allow_filtered=True, exact_cases=True)
        ENV["IRONLEAF_ALLOWED_UUID"] = "01010101-0101-0101-0101-010101010101"
        ENV.pop("IRONLEAF_SESSION_ROOT", None); ENV.pop("IRONLEAF_SESSION_EPOCH", None); ENV.pop("IRONLEAF_YARD_PROFILE", None)
        bounded("config-startup", [str(BASE / "target/x86_64-unknown-linux-gnu/release/ironleaf-railway-playtest"), "--check-config"], 10)
        records = [event for event in events if event.get("label") == "config-startup"]
        require(len(records) == 1, "ambiguous startup phase")
        startup = phase_bytes(BASE / "evidence/config-startup.stdout.log", records[0], "config-startup", "stdout")
        require(startup == b"Original Railway worker config valid: TCP25565; fixed 60-second Play profile; controlled cobblestone/resource yard; explicit session policy; no storage/runtime/native/network started.\nOriginal controlled yard profile: legacy8\n", "unexpected config startup output")
        status = "PASS"
    except BaseException as error:
        failure = error_details(error); raise
    finally:
        try:
            phase = "source-bookend-after"; after = bookend(); require(after == before, "source bookend changed")
            for path, expected in FILES.items():
                require(hashlib.sha256((SOURCE / path).read_bytes()).hexdigest() == expected, "affected SHA drift: " + path)
            verified = True; sample()
        except BaseException as error:
            status = "FAIL"
            if failure is None: failure = error_details(error)
            else: secondary_failures.append(error_details(error))
        finally:
            emit_result({"status": status, "failure": failure, "source": COMMIT, "tree": TREE, "secondary_failures": secondary_failures, "source_blobs": before, "source_before_sha256": inventory_digest(before), "source_after_sha256": inventory_digest(after), "source_before_count": len(before), "source_after_count": len(after) if after is not None else None, "source_bookend_passed": verified, "events": events, "console_raw_bytes": console_bytes, "scope": "7b BC selected native custody, provider, Railway feature and two allocator cases, feature clippy, release binary and config-only startup; no live server, full suite, client, deployment or parity qualification", "limits": "sampled observations; GitHub job VM teardown is final isolation"}, save=True)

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
