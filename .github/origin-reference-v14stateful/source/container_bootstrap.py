"""Original explicit stage and pre-admission entries for sealed capsules.
No entry runs automatically. Host owner must admit the complete pinned worker.
"""
import hashlib
import json
import os
from pathlib import Path
import selectors
import sys
import time

import capsule_clock as checks


def emit(value, maximum=1024 * 1024):
    data = json.dumps(value, sort_keys=True, separators=(",", ":"),
                      ensure_ascii=True, allow_nan=False).encode() + b"\n"
    checks.require(len(data) <= maximum, "bootstrap_event_capacity")
    checks.require(sys.stdout.buffer.write(data) == len(data), "bootstrap_event_short_write")
    sys.stdout.buffer.flush()


def frame(deadline, maximum):
    """One exact bounded newline frame; host awaits acknowledgement before next.
    Refuse any coalesced trailing control bytes rather than lose/reinterpret them.
    """
    selector, result = selectors.DefaultSelector(), bytearray()
    selector.register(sys.stdin.buffer, selectors.EVENT_READ)
    try:
        while time.monotonic() < deadline:
            for key, _ in selector.select(min(0.05, max(0, deadline - time.monotonic()))):
                piece = os.read(key.fd, min(65536, maximum - len(result) + 1))
                checks.require(piece, "bootstrap_control_EOF")
                result.extend(piece)
                checks.require(len(result) <= maximum, "bootstrap_control_capacity")
                if b"\n" in result:
                    checks.require(result.endswith(b"\n") and result.count(b"\n") == 1,
                                   "bootstrap_single_control_frame")
                    return bytes(result)
        raise checks.Refused("bootstrap_control_deadline")
    finally:
        selector.close()


def provider_frame(data, prefix):
    checks.require(data.startswith(prefix), "provider_binding_frame_prefix")
    def unique(pairs):
        result = {}
        for key, value in pairs:
            checks.require(key not in result, "duplicate_binding_key")
            result[key] = value
        return result
    return json.loads(data[len(prefix):-1], object_pairs_hook=unique)


def retain_provider_proof(phase, proof):
    data = json.dumps({"provider_metadata_phase": phase, "provider_view_proof": proof},
                      sort_keys=True, separators=(",", ":"), allow_nan=False).encode() + b"\n"
    checks.require(len(data) <= 4096 and sys.stderr.buffer.write(data) == len(data),
                   "provider_metadata_receipt_bound")
    sys.stderr.buffer.flush()


def stage_entry(common_work_deadline, probe, receiver, inventory, provider,
                expected_provider_digest, collection_deadline):
    """Only networkless artifact reception and inventory; never launches Java.
    Stage remains mounted/idle until the exact EXIT frame after capture binds RO.
    """
    with checks.hard_deadline(common_work_deadline):
        checks.require(os.getpid() == 1, "stage_private_pid_one")
        data = frame(min(collection_deadline, time.monotonic() + 10), 1024 * 1024)
        value = provider_frame(data, b"PROVIDER ")
        checks.require(type(value) is dict and set(value) == {"provider_view"}, "stage_provider_fields")
        runtime = probe.inspect_runtime()
        proof = provider.verify_view(value["provider_view"], expected_provider_digest,
                                     collection_deadline, runtime["mounts"])
        retain_provider_proof("stage", proof)
        emit({"event": "stage_blocked", "runtime": runtime,
              "provider_view_sha256": expected_provider_digest,
              "provider_view_proof": proof,
              "runtime_invoked": False, "network_used_in_container": False})
        report = receiver.receive_artifacts(sys.stdin.buffer, common_work_deadline)
        tree = inventory.inventory(Path("/staging/runtime") / checks.JRE_NAME,
                                   report["members"], checks.JRE_SHA256, common_work_deadline)
        # The content manifest supersedes the redundant archive header rows.
        # No file, ELF edge or saved-world coverage is dropped from that manifest.
        report.pop("members")
        report["jre_manifest"] = tree
        emit({"event": "stage_ready", "report": report})
        checks.require(frame(common_work_deadline, 5) == b"EXIT\n", "stage_exit_frame")
        checks.tick(common_work_deadline)
    return 0


def capture_entry(common_work_deadline, console, probe, inventory,
                  expected_scope, expected_receipt_digest, expected_manifest_digest,
                  provider, expected_provider_digest, collection_deadline):
    """Blocked overlap phase has no Java. Existing strict console owns admission.
    The configured full-resource runtime probe executes only after ROOT's exact
    stage-absence/full-limit checks and the source-bound ADMIT frame.
    """
    with checks.hard_deadline(common_work_deadline):
        checks.require(os.getpid() == 1, "capture_private_pid_one")
        data = frame(min(common_work_deadline, time.monotonic() + 10), 1024 * 1024)
        value = provider_frame(data, b"BIND ")
        checks.require(type(value) is dict and set(value) == {"jre_manifest", "provider_view"},
                       "capture_binding_fields")
        tree = inventory.JreTreeVerifier(value["jre_manifest"])
        checks.require(tree.manifest_sha256 == expected_manifest_digest,
                       "capture_JRE_manifest_binding")
        rows = probe.mounts(probe.read_small("/proc/self/mountinfo", 65536))
        proof = provider.verify_view(value["provider_view"], expected_provider_digest,
                                     collection_deadline, rows)
        retain_provider_proof("capture-before-ADMIT", proof)
        # Actual mount RO/contents are checked by the original console after
        # full-resource admission; host inspect independently checks overlap now.
        emit({"event": "capture_blocked", "source_scope": expected_scope,
              "receipt_sha256": expected_receipt_digest,
              "jre_manifest_sha256": expected_manifest_digest,
              "provider_view_sha256": expected_provider_digest,
              "provider_view_proof": proof,
              "runtime_invoked": False}, 4096)
        return console.main(probe, tree, expected_scope, expected_receipt_digest)
