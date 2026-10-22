"""Original exact bindings for the source-only one-origin controller.
Only a reviewed caller supplies actual collector, sources, ROOT run record and
owned directories. Construction performs no download, Docker or JVM operation.
"""
import hashlib
import json
import math
import os
from pathlib import Path
import signal
import stat
import sys
import time
import types

import capsule_sources as source_code
import capture_controller as controller_checks
from capture_profile import require
import host_sender
import jre_inventory
import provider_view
import runtime_stage as checks


def load_original(name, source):
    """Load exact already hash-pinned own code without a filesystem finder."""
    require(name not in sys.modules and name.isidentifier(), "own_module_collision")
    module = types.ModuleType(name)
    module.__file__ = "<reviewed-own:" + name + ">"
    sys.modules[name] = module
    exec(compile(source, module.__file__, "exec"), module.__dict__)
    return module


def unique_json(raw):
    def unique(pairs):
        result = {}
        for key, value in pairs:
            require(key not in result, "duplicate_control_JSON_key")
            result[key] = value
        return result
    return json.loads(raw, object_pairs_hook=unique)


def classify_absence(resource, exact_ref, result):
    """Exact CLI error protocol only; connection/authorization errors refuse.
    These pinned error forms must be checked against the selected Docker CLI;
    no arbitrary nonzero exit or substring establishes resource absence.
    """
    require(resource in ("container", "volume", "image"), "fixed_absence_kind")
    require(type(exact_ref) is str and exact_ref and "\n" not in exact_ref,
            "exact_absence_reference")
    forms = {
        "container": ["Error: No such object: ", "Error response from daemon: No such container: "],
        "volume": ["Error response from daemon: get ", "Error: No such volume: "],
        "image": ["Error: No such image: ", "Error response from daemon: No such image: "],
    }
    expected = [(prefix + exact_ref + (": no such volume" if prefix.endswith("get ") else "") + "\n").encode()
                for prefix in forms[resource]]
    require(result.get("exit_code") == 1 and result.get("stdout") == b"\n"
            and result.get("stderr") in expected, "exact_formatted_Docker_NoSuch_response")
    return {"absent": True, "resource": resource, "reference": exact_ref,
            "classification": "exact_no_such"}


class Bindings:
    """Callback set with one host-provider instance and one60s watchdog.
    Source dictionary is exact UTF-8 bytes decoded without newline conversion.
    `mount_plan` below is the separately pinned provider pure consumer.
    """
    def __init__(self, *, sources, identity, collector, provider_contract, spec,
                 initial_profile, initial_binds, guard, watchdog_handler,
                 admission, owned_root, work_end, control_source_paths):
        self.sources, self.identity = sources, identity
        self.collector, self.contract, self.spec = collector, provider_contract, spec
        self.initial_profile, self.initial_binds = initial_profile, initial_binds
        self.guard, self.watchdog_handler = guard, watchdog_handler
        self.collection_deadline = guard.started + 60
        self.guard_active = True
        self.admission, self.root, self.work_end = admission, Path(owned_root), work_end
        self.control_source_paths = list(control_source_paths)
        self.initial_plan = self.contract.live_mount_plan(initial_profile, spec, provider_bind_budget=256)
        self.receipt, self.receipt_digest = None, None
        self.console_protocol = load_original("capture_protocol",
            source_code.capture_protocol(sources["reused-v6/capture_protocol.py"]))

    def _rows(self, pairs):
        return [source_code.source_row(name, text) for name, text in pairs]

    def _common(self, kind):
        return [("elf_inventory", self.sources["elf_inventory.py"]),
                ("jre_inventory", self.sources["jre_inventory.py"]),
                ("provider_view", self.sources["provider/provider_view.py"]),
                ("runtime_probe", source_code.runtime_probe(self.sources["reused-v6/runtime_probe_v5.py"],
                    self.identity.uid, self.identity.gid, kind)),
                ("capsule_clock", source_code.capture_clock(self.sources["runtime_stage.py"]))]

    def stage_spec(self):
        view = provider_view.make_view(self.initial_profile, self.initial_plan)
        self.initial_view = view
        view_digest = provider_view.digest(view)
        self.initial_view_digest = view_digest
        pairs = [("runtime_stage", self.sources["runtime_stage.py"]),
                 ("runtime_stage_v2", self.sources["runtime_stage_v2.py"]), *self._common("stage"),
                 ("container_bootstrap", self.sources["container_bootstrap.py"])]
        entry = ("raise SystemExit(sys.modules['container_bootstrap'].stage_entry("
                 + repr(self.work_end)
                 + ",sys.modules['runtime_probe'],sys.modules['runtime_stage_v2'],sys.modules['jre_inventory'],"
                 "sys.modules['provider_view']," + repr(view_digest) + ","
                 + repr(self.collection_deadline) + "))")
        command = source_code.capsule(self._rows(pairs), entry)
        return {"command": command, "readonly_binds": self.initial_binds,
                "source_scope": self.identity.source_scope,
                "capsule_sha256": hashlib.sha256(command[5].encode()).hexdigest(),
                "provider_view": view, "provider_view_sha256": view_digest}

    def send_artifacts(self, attachment, work_end):
        require(work_end == self.work_end and self.guard_active, "same_artifact_watchdog_and_clock")
        return host_sender.send_artifacts(attachment, work_end,
                                         active_watchdog_handler=self.watchdog_handler)

    def validate_stage(self, context):
        require(type(context) is dict and set(context) == {"stage_blocked", "stage_ready", "artifact_receipt"},
                "explicit_stage_validation_context")
        event = context["stage_ready"]
        runtime = context["stage_blocked"].get("runtime", {})
        provider_proof = context["stage_blocked"].get("provider_view_proof", {})
        require(context["stage_blocked"].get("provider_view_sha256") == self.initial_view_digest
                and provider_proof.get("view_sha256") == self.initial_view_digest
                and provider_proof.get("complete_membership_and_metadata") is True
                and provider_proof.get("readonly_namespace") is True
                and provider_proof.get("payload_body_bytes_read") == 0,
                "actual_stage_provider_destination_view")
        controller_checks.validate_provider_receipt(proof=provider_proof,
            view=self.initial_view, expected_digest=self.initial_view_digest)
        require(runtime.get("uid") == self.identity.uid and runtime.get("gid") == self.identity.gid
                and runtime.get("capabilities_zero") is True and runtime.get("seccomp_filter") is True
                and runtime.get("no_new_privileges") is True, "staging_actual_runtime_guard_evidence")
        require(type(event) is dict and set(event) == {"event", "report"}
                and event["event"] == "stage_ready", "exact_stage_ready_event")
        report = event["report"]
        require(type(report) is dict and report.get("schema") == "ironleaf-networkless-artifact-stage-v2"
                and report.get("runtime_invoked") is False and report.get("runtime_admitted") is False
                and report.get("network_used_in_container") is False, "stage_no_runtime_claim")
        for key, size, digest in (("archive", checks.JRE_BYTES, checks.JRE_SHA256),
                                  ("jar", checks.JAR_BYTES, checks.JAR_SHA256)):
            require(report.get(key, {}).get("bytes") == size
                    and report[key].get("sha256") == digest, "stage_artifact_identity")
        require(report["jar"].get("sha1") == checks.JAR_SHA1, "stage_Mojang_SHA1")
        streamed = context["artifact_receipt"]
        require(streamed.get("artifact_host_disk_bytes") == 0
                and streamed.get("maximum_user_artifact_block_bytes") == 65536,
                "no_unbudgeted_host_artifact_copy")
        for remote, staged in (("jre", "archive"), ("jar", "jar")):
            require(all(streamed[remote].get(key) == report[staged].get(key)
                        for key in ("bytes", "sha256", "sha1")), "host_to_helper_artifact_identity")
        require(type(report.get("runtime_allocated_bytes")) is int
                and 0 < report["runtime_allocated_bytes"] <= 192 * checks.MIB,
                "stage_runtime_actual_allocated_bound")
        jre_inventory.JreTreeVerifier(report["jre_manifest"])
        self._control_json("staged-artifacts.json", report)
        return {**report, "stage_validated": True, "source_scope": self.identity.source_scope,
                "jre_manifest_sha256": report["jre_manifest"]["manifest_sha256"]}

    def augment_provider(self, stage):
        require(self.guard_active, "same_provider_instance_watchdog_required")
        spec = self.contract.make_spec(self.spec["controller_sha256"], self.spec["required_imports"],
                                       **jre_inventory.native_seed_context(stage["jre_manifest"]))
        self.collector.augment_native(spec)
        profile = self.collector.snapshot()
        plan = self.contract.live_mount_plan(profile, spec, provider_bind_budget=256)
        # One fixed root-owned complete stdlib group; no data copies or guessed
        # providers. Concrete mount-plan schema is bound by the provider source.
        self._control_json("host-provider.json", profile)
        self._control_json("host-provider-mount-plan.json", plan)
        self.final_provider, self.final_plan, self.final_spec = profile, plan, spec
        return {"profile": profile, "spec": spec, "mount_plan": plan,
                "provider_augmented": True, "source_scope": self.identity.source_scope}

    def capture_spec(self, stage, provider):
        manifest = stage["jre_manifest"]
        view = provider_view.make_view(provider["profile"], provider["mount_plan"])
        self.capture_view = view
        view_digest = provider_view.digest(view)
        now = int(time.time())
        expires = min(self.admission["expires_utc_epoch"], now + 3600)
        require(now + 300 <= expires, "remaining_human_approved_capture_window")
        self.receipt = {"purpose": "minecraft26.3-seed0-origin-partial-poststop-v1",
            "human_eula_acceptance": self.admission["human_eula_acceptance"],
            "human_run_consent": self.admission["human_run_consent"],
            "human_record_sha256": self.admission["human_record_sha256"],
            "jar_sha256": checks.JAR_SHA256, "jdk_tree_sha256": manifest["manifest_sha256"],
            "source_scope_sha256": self.identity.source_scope,
            "world_path": "/world/seed0-origin-001", "capture_path": str(self.root),
            "eula_bytes_sha256": hashlib.sha256(b"eula=true\n").hexdigest(),
            "run_token": self.identity.token, "issued_utc_epoch": now, "expires_utc_epoch": expires}
        self.receipt_digest = hashlib.sha256(source_code.canonical(self.receipt)).hexdigest()
        self._control_json("run-consent-binding.json", self.receipt)
        accepted_source = source_code.acceptance(self.sources["reused-v6/acceptance.py"],
                                                 manifest["manifest_sha256"], str(self.root))
        self.acceptance = load_original("acceptance", accepted_source)
        pairs = [*self._common("capture"),
                 ("capture_protocol", source_code.capture_protocol(self.sources["reused-v6/capture_protocol.py"])),
                 ("acceptance", accepted_source),
                 ("inner_console", source_code.inner_console(self.sources["reused-v6/inner_console.py"], self.identity.uid)),
                 ("container_bootstrap", self.sources["container_bootstrap.py"])]
        entry = ("raise SystemExit(sys.modules['container_bootstrap'].capture_entry("
                 + repr(self.work_end) + ",sys.modules['inner_console'],sys.modules['runtime_probe'],"
                 "sys.modules['jre_inventory']," + repr(self.identity.source_scope) + ","
                 + repr(self.receipt_digest) + "," + repr(manifest["manifest_sha256"]) + ","
                 "sys.modules['provider_view']," + repr(view_digest) + ","
                 + repr(self.collection_deadline) + "))")
        command = source_code.capsule(self._rows(pairs), entry)
        return {"command": command,
                "readonly_binds": [[row["source"], row["destination"]]
                                   for row in provider["mount_plan"]["mounts"]],
                "source_scope": self.identity.source_scope,
                "capsule_sha256": hashlib.sha256(command[5].encode()).hexdigest(),
                "binding": {"jre_manifest": manifest, "provider_view": view},
                "provider_view": view, "provider_view_sha256": view_digest,
                "receipt_sha256": self.receipt_digest,
                "jre_manifest_sha256": manifest["manifest_sha256"]}

    def consent(self, binding):
        require(binding["receipt_sha256"] == self.receipt_digest
                and binding["source_scope"] == self.identity.source_scope, "same_run_consent_binding")
        receipt = self.acceptance.decode(source_code.canonical(self.receipt))
        receipt.validate(self.identity.source_scope, self.receipt_digest)
        return {"consent_validated": True, "receipt": dict(self.receipt)}

    def validate_capture_blocked(self, event, binding):
        expected = {key: binding[key] for key in ("source_scope", "receipt_sha256", "jre_manifest_sha256",
                                                 "provider_view_sha256")}
        require(source_code.canonical(event) == source_code.canonical({"event": "capture_blocked",
                **expected, "runtime_invoked": False, "provider_view_proof": event.get("provider_view_proof")}),
                "source_bound_pre_admission_capture_event")
        controller_checks.validate_provider_receipt(proof=event.get("provider_view_proof"),
            view=self.capture_view, expected_digest=binding["provider_view_sha256"])
        # Bookend source directories/files AFTER the capture's nonrecursive RO
        # binds exist, on the SAME collector/read ledger and original60s alarm.
        require(self.guard_active, "same_post_bind_provider_watchdog")
        profile = self.collector.snapshot()
        plan = self.contract.live_mount_plan(profile, self.final_spec, provider_bind_budget=256)
        stable = lambda mounts: [{key: value for key, value in row.items()
                                  if key != "complete_tree_profile_sha256"} for row in mounts]
        require(stable(plan["mounts"]) == stable(self.final_plan["mounts"]),
                "post_bind_provider_identity_changed")
        for row in plan["mounts"]:
            if row["kind"] == "directory":
                require(row["complete_tree_profile_sha256"] == profile["manifest_sha256"],
                        "current_complete_STDlib_profile_binding")
        self._control_json("post-bind-provider-bookend.json", {
            "profile_sha256": profile["manifest_sha256"],
            "before_profile_sha256": self.final_provider["manifest_sha256"],
            "stable_mounts_sha256": hashlib.sha256(source_code.canonical(stable(plan["mounts"]))).hexdigest(),
            "collector": profile["collector"], "stable_source_bindings": True})
        self.guard.__exit__(None, None, None)
        self.guard_active = False
        return True

    def verify_tar(self, path, digest, deadline):
        return self.console_protocol.verify_tar(path, digest, deadline)

    classify_absence = staticmethod(classify_absence)

    def prepare_cleanup(self):
        if self.guard_active:
            self.guard.finish_collection()
            self.guard_active = False

    def _control_json(self, name, value):
        data = source_code.canonical(value) + b"\n"
        require(len(data) <= 1024 * 1024, "control_record_byte_cap")
        with (self.root / name).open("xb") as sink:
            require(sink.write(data) == len(data), "control_record_short_write")

    def accounting(self, context):
        """Actual blocks only for exact source packet and this owned control root.
        Run log and hostTAR are separately capped slots, never counted free.
        No unowned filesystem or Docker-root walk.
        """
        require(time.monotonic() < context["deadline"], "owned_control_accounting_deadline")
        paths = [*self.control_source_paths, self.root]
        for parent, directories, files in os.walk(self.root, followlinks=False,
                                                onerror=lambda error: (_ for _ in ()).throw(error)):
            require(len(paths) <= 256, "finite_owned_control_file_count")
            for name in directories:
                value = (Path(parent) / name).lstat()
                require(stat.S_ISDIR(value.st_mode) and not stat.S_ISLNK(value.st_mode),
                        "ordinary_owned_control_directory")
                paths.append(Path(parent) / name)
            for name in files:
                if name not in ("events.jsonl", "stage-stderr.bin", "capture-stderr.bin", "origin-export.tar"):
                    paths.append(Path(parent) / name)
        total, seen = 0, set()
        for path in paths:
            require(time.monotonic() < context["deadline"], "owned_control_accounting_deadline")
            value = Path(path).lstat()
            require(stat.S_ISREG(value.st_mode) or stat.S_ISDIR(value.st_mode), "ordinary_control_node")
            require(value.st_uid in (0, os.geteuid()) and not value.st_mode & 0o022,
                    "owned_control_node_custody")
            key = (value.st_dev, value.st_ino)
            require(key not in seen, "duplicate_control_node_accounting")
            seen.add(key)
            total += value.st_blocks * 512
        return {"control_file_allocated_bytes": total}
