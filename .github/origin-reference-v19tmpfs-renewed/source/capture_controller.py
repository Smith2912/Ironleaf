"""Original, explicitly invoked orchestration for the separately admitted worker.

Importing this file performs no discovery, process start, network or file write.
The owner supplies the already pinned engine, source/capsule/provider callbacks,
original console protocol and explicit human-consent validator. None of these
objects, an inspect result, or this controller grants runtime authority.

This controller supports only the owned original empty-image full profile. It
retains a partial post-stop origin capture; it does not establish generation
identity, adjacent-chunk coverage, zero ticks, native provenance or parity.
The owning worker must enforce the outer 300-second watchdog, including trusted
callbacks. Clock checks here do not interrupt an arbitrary blocking callback.
"""
from dataclasses import dataclass
import hashlib
import json
import math
import os
from pathlib import Path
import re
import stat
import time

import container_checks
import control_accounting
from capsule_sources import RAW_EXPORT_PATHS
from capture_profile import (Handoff, IMAGE_PROJECTION, MIB, Refused, create_args,
                             CAPTURE_MEMORY_MIB, OFFLINE_STAGE_RESERVE_MIB,
                             require, resource_update_args, validate_empty_image,
                             validate_volume, volume_create_args)


HEX64 = re.compile(r"[0-9a-f]{64}\Z")
INSPECT_CAP = 262144
CONTROL_CAP = MIB
VOLUME_KINDS = ("archive", "runtime", "jar", "world")


def _digest(value):
    return type(value) is str and HEX64.fullmatch(value) is not None


def _unique(pairs):
    result = {}
    for key, value in pairs:
        require(key not in result, "duplicate_controller_JSON_key")
        result[key] = value
    return result


def _encode(value, maximum, prefix=b"", newline=False):
    """Bound each append, including framing, before retaining encoded bytes."""
    result = bytearray(prefix)
    suffix = 1 if newline else 0
    require(len(result) + suffix <= maximum, "controller_JSON_frame_cap")
    encoder = json.JSONEncoder(sort_keys=True, separators=(",", ":"),
                               ensure_ascii=True, allow_nan=False)
    for piece in encoder.iterencode(value):
        data = piece.encode("ascii")
        require(len(result) + len(data) + suffix <= maximum, "controller_JSON_frame_cap")
        result.extend(data)
    if newline:
        result.append(10)
    return bytes(result)


def _diagnostic_value(value, present):
    """Finite typed projection of parsed inspect data, never a command body."""
    result = {"present": present, "type": type(value).__name__}
    if type(value) is str:
        result.update(value=value[:16], characters=len(value), truncated=len(value) > 16)
    elif value is None or type(value) is bool:
        result["value"] = value
    elif type(value) is int:
        if value.bit_length() <= 64:
            result["value"] = value
        else:
            result["omitted"] = "integer_exceeds_64_bits"
    elif type(value) is float:
        result["value"] = value if math.isfinite(value) else str(value)
    elif type(value) in (list, dict):
        result["items"] = len(value)
    else:
        result["omitted"] = "non_JSON_type"
    return result


def _command_digest(value):
    """Hash the complete compact canonical JSON value without retaining its body."""
    digest, count = hashlib.sha256(), 0
    try:
        encoder = json.JSONEncoder(sort_keys=True, separators=(",", ":"),
                                   ensure_ascii=True, allow_nan=False)
        for piece in encoder.iterencode(value):
            data = piece.encode("ascii")
            digest.update(data)
            count += len(data)
        return {"canonical_sha256": digest.hexdigest(), "canonical_bytes": count}
    except (TypeError, ValueError, OverflowError, RecursionError):
        return {"canonical_available": False}


def _command_failure_diagnostic(identity, image_id, python_command, actual):
    """Report all ten command predicates from the same already parsed inspect.

    Diagnostic information cannot admit a container or replace the original
    refusal. JSON encoding below bounds the complete auxiliary field to 4096.
    """
    config = actual.get("Config", {})
    predicates = {
        "Image": config.get("Image") == image_id,
        "Cmd": config.get("Cmd") == python_command,
        "Entrypoint": not config.get("Entrypoint"),
        "Healthcheck": not config.get("Healthcheck"),
        "User": config.get("User") == str(identity.uid) + ":" + str(identity.gid),
        "Hostname": config.get("Hostname") == "localhost",
        "WorkingDir": config.get("WorkingDir") == "/",
        "OpenStdin": config.get("OpenStdin") is True,
        "Tty": config.get("Tty") is False,
        "StdinOnce": config.get("StdinOnce") is True,
    }
    fields = {key: _diagnostic_value(config.get(key), key in config)
              for key in predicates if key != "Cmd"}
    command = {"present": "Cmd" in config, "type": type(config.get("Cmd")).__name__,
               "equals_expected": predicates["Cmd"], **_command_digest(config.get("Cmd"))}
    result = {"schema": "ironleaf-container-command-failure-v1", "predicates": predicates,
              "actual_fields": fields, "Cmd": command,
              "expected_Cmd": _command_digest(python_command)}
    _encode(result, 4096)
    return result


def _start_state(actual, status, running):
    """Only an exact healthy created or running state participates in startup."""
    state = actual.get("State")
    return (type(state) is dict and state.get("Status") == status
            and state.get("Running") is running and state.get("Paused") is False
            and state.get("Restarting") is False and state.get("OOMKilled") is False
            and state.get("Dead") is False and state.get("Error") == ""
            and type(state.get("ExitCode")) is int and state["ExitCode"] == 0)


def _state_failure_diagnostic(actual, running):
    """Bounded projection of the existing inspect; no additional observation."""
    state = actual.get("State", {})
    fields = ("Status", "Running", "Paused", "Restarting", "OOMKilled", "Dead",
              "Pid", "ExitCode", "Error", "StartedAt", "FinishedAt")
    result = {"schema": "ironleaf-container-state-failure-v1", "expected_running": running,
              "actual_fields": {key: _diagnostic_value(state.get(key), key in state)
                                for key in fields},
              "original_predicates": {"Running": state.get("Running") is running,
                  "Paused": state.get("Paused") is False,
                  "Restarting": state.get("Restarting") is False,
                  "OOMKilled": state.get("OOMKilled") is False,
                  "Error": not state.get("Error")},
              "strict_safe_created": _start_state(actual, "created", False),
              "strict_running": _start_state(actual, "running", True),
              "Error_canonical": _command_digest(state.get("Error"))}
    # Preserve useful ASCII error detail while bounding escaped Unicode too.
    # Dates retain up to 64 characters; no field can consume the whole frame.
    for key, characters, encoded_cap in (("Error", 256, 512),
                                          ("StartedAt", 64, 160), ("FinishedAt", 64, 160)):
        value = state.get(key)
        if type(value) is str:
            preview = value[:characters]
            while len(_encode(preview, 4096)) > encoded_cap:
                preview = preview[:-1]
            result["actual_fields"][key].update(value=preview, truncated=len(value) > len(preview))
    _encode(result, 4096)
    return result


def _terminal_event_diagnostic(value):
    """Bounded auxiliary identity/preview of a parsed frame, never acceptance."""
    result = {"schema": "ironleaf-capture-terminal-event-diagnostic-v1",
              "frame_type": type(value).__name__}
    for key, maximum in (("event", 64), ("reason", 256)):
        present = type(value) is dict and key in value
        field = value.get(key) if present else None
        projected = _diagnostic_value(field, present)
        if type(field) is str:
            projected.update(value=field[:maximum], characters=len(field), truncated=len(field) > maximum)
        result[key] = projected
    try:
        encoded = _encode(value, 128 * 1024)
        result.update(canonical_sha256=hashlib.sha256(encoded).hexdigest(),
                      canonical_bytes=len(encoded))
    except Exception:
        result["canonical_available"] = False
    _encode(result, 4096)
    return result


def validate_provider_receipt(proof, view, expected_digest):
    """Exact V2 metadata receipt, with no body reads or safety admission."""
    require(type(view) is dict and view.get("schema") == "ironleaf-container-provider-view-v2"
            and _digest(view.get("source_profile_sha256")) and _digest(expected_digest),
            "provider_V2_view_identity")
    for key in ("files", "directories", "links", "file_bindings", "python_source_bindings"):
        require(type(view.get(key)) is list, "provider_V2_view_inventory")
    require(hashlib.sha256(_encode(view, MIB)).hexdigest() == expected_digest,
            "provider_V2_view_digest")
    expected = {
        "schema": "ironleaf-container-provider-view-v2", "view_sha256": expected_digest,
        "source_profile_sha256": view["source_profile_sha256"],
        "stdlib_nodes_rechecked": sum(len(view[key]) for key in ("files", "directories", "links")),
        "file_bindings_rechecked": len(view["file_bindings"]),
        "python_source_bindings_rechecked": len(view["python_source_bindings"]),
        "source_safety_attested": False, "complete_membership_and_metadata": True,
        "readonly_namespace": True, "payload_body_bytes_read": 0,
        "runtime_admitted": False, "provenance_attested": False, "reference_attempt_started": False,
    }
    # Canonical JSON distinguishes integer/boolean/float and rejects nonfinite
    # values, missing fields, extra fields and every legacy receipt shape.
    require(type(proof) is dict and _encode(proof, 4096) == _encode(expected, 4096),
            "exact_provider_V2_receipt")
    return dict(proof)


@dataclass(frozen=True)
class Callbacks:
    """All callables are explicit, already pinned owner seams, not discoveries.

    stage_spec() -> {source_scope, capsule_sha256, command, readonly_binds,
      provider_view, provider_view_sha256}.
      command is the reviewed six-element Python argv; capsule_sha256 hashes
      command[5]'s UTF-8 bytes. provider_view_sha256 hashes the compact sorted
      ensure_ascii/allow_nan=False canonical view JSON without a newline.
      The sealed stage capsule verifies this digest and actual read-only mount/
      FD metadata before stage_blocked. Provider byte/ELF qualification stays
      external; the controller sends its bounded PROVIDER frame before waiting.
    send_artifacts(attachment, work_end) -> bounded artifact identity receipt;
      reuse host_sender and its common watchdog, no copies/retries/fallback.
    validate_stage({stage_blocked, stage_ready, artifact_receipt}) -> dict with
      stage_validated=True, source_scope, jre_manifest, jre_manifest_sha256.
      Reuse the original manifest/inventory validator; do not trust a new hash
      of re-serialized manifest JSON instead of its established manifest hash.
    augment_provider(validated_stage) -> dict with provider_augmented=True and
      source_scope. This owns final JRE ELF closure and the same collector clock.
    capture_spec(validated_stage, provider) -> stage_spec fields plus binding
      exactly {'jre_manifest': validated manifest, 'provider_view': provider_view},
      jre_manifest_sha256 and receipt_sha256. The sealed capsule embeds these
      exact expected digests, including the final provider_view_sha256, and
      verifies the provider view before emitting capture_blocked.
    consent(binding_context) -> {consent_validated: True, receipt: plain dict}.
      MUST reuse the pinned Acceptance decode/validate, exact time/path/JAR/JRE/
      scope/human-record bindings, not manufacture acceptance. Called once.
    validate_capture_blocked(event, binding_context) -> True, independently
      checks the sealed expected scope, consent digest, manifest and provider
      view bindings. Its context includes provider_view_sha256.
    verify_tar(path, manifest_sha256, work_end) -> the reused bounded protocol
      verifier result with manifest_sha256. It never extracts paths to the host.
    classify_absence(resource, exact_reference, raw_result) ->
      {absent: True, resource, reference, classification: 'exact_no_such'} ONLY
      for a pinned whole-stderr Docker NoSuch response naming that exact object.
      Unknown daemon, transport and permission errors MUST refuse. This module
      additionally requires exit1, the exact formatted-inspector stdout newline,
      and bounded nonempty stderr. No other stdout shape establishes absence.
    accounting(context) -> {control_file_allocated_bytes: exact int >= 0}.
      Collect actual allocated bytes of only the owner's control files/ledger,
      including newly written evidence, without a Docker-root inventory. The
      controller reuses control_accounting.charge with actual inspect SizeRw,
      raw-response lengths, create argv bytes and mount nodes in context.
    prepare_cleanup() -> None. End the collector phase and restore the SAME
      original absolute 300-second outer watchdog before cleanup. It may not
      reset/extend collection or the worker clock, and performs no Docker I/O.
    console_protocol is the already pinned original/derivative module exposing
      COMMANDS and semantic(). No import-path search is performed here.

    Callbacks must honor context deadlines and the owner's outer watchdog.
    Their return values are declarations checked for composition, not native
    authentication or additional execution authority.
    """
    stage_spec: object
    send_artifacts: object
    validate_stage: object
    augment_provider: object
    capture_spec: object
    consent: object
    validate_capture_blocked: object
    verify_tar: object
    classify_absence: object
    accounting: object
    prepare_cleanup: object
    console_protocol: object


class Controller:
    def __init__(self, engine, identity, image_inspect, *, image_owned,
                 callbacks, export_tar, clock=time.monotonic):
        require(image_owned is True, "controller_requires_owned_original_empty_image")
        require(type(callbacks) is Callbacks, "explicit_controller_callbacks")
        for name in Callbacks.__dataclass_fields__:
            if name != "console_protocol":
                require(callable(getattr(callbacks, name)), "missing_controller_callback_" + name)
        require(callable(getattr(callbacks.console_protocol, "semantic", None))
                and type(getattr(callbacks.console_protocol, "COMMANDS", None)) is tuple
                and len(callbacks.console_protocol.COMMANDS) == 8,
                "pinned_original_eight_command_protocol_required")
        self.engine, self.identity, self.callbacks, self.clock = engine, identity, callbacks, clock
        self.image_id = validate_empty_image(identity, image_inspect)
        self.image_size = image_inspect["Size"]
        require(all(type(value) in (int, float) and math.isfinite(value) for value in
                    (engine.started, engine.work_end, engine.end))
                and engine.work_end == engine.started + 280
                and engine.end == engine.started + 300, "one_engine_300_280_clock")
        require(all(record.get("reaped") is True and record.get("group_absent") is True
                    for _, record in engine.active)
                and all(attachment.finished and attachment.record.get("reaped") is True
                        and attachment.record.get("group_absent") is True
                        for attachment in engine.attachments), "no_live_preexisting_engine_children")
        self.export_tar = Path(export_tar)
        require(self.export_tar.is_absolute() and ".." not in self.export_tar.parts,
                "explicit_owned_export_destination")
        self.handoff = Handoff()
        self.containers, self.volumes = {}, {}
        self.image_removed = False
        self.image_remove_attempted = False
        self.used = False
        self.admit_deadline = None
        self.cleanup_deadline = None
        self.report = {"schema": "ironleaf-origin-controller-result-v1", "passed": False,
                       "source_scope": identity.source_scope, "run_token": identity.token,
                       "image_id": self.image_id, "phase": "fresh", "events": [],
                       "failure": None, "cleanup_errors": [], "owned_children_stopped": False,
                       "owned_resources_absent": False, "generation_identity_established": False,
                       "adjacent_chunk_coverage_established": False, "zero_tick_claim": False,
                       "native_provenance_authenticated": False, "vanilla_parity": False}
        self.report["configured_container_memory_scope"] = {
            "stage_only_MiB": 2304, "stage_idle_or_retired_reserve_MiB": OFFLINE_STAGE_RESERVE_MIB,
            "capture_overlap_and_full_MiB": CAPTURE_MEMORY_MIB,
            "aggregate_container_domains_MiB": OFFLINE_STAGE_RESERVE_MIB + CAPTURE_MEMORY_MIB,
            "retired_reserve_replaces_live_stage_allowance": True,
            "retired_reserve_held_until_run_end": True,
            "read_only_mount_proves_charge_transfer": False,
            "host_controller_CLI_daemon_global_physical_RAM_measured": False,
            "JVM_memory_sufficiency_established": False}
        self._tick(engine.work_end)

    def _tick(self, deadline):
        now = self.clock()
        require(type(now) in (int, float) and math.isfinite(now)
                and self.engine.started <= now < deadline <= self.engine.end,
                "controller_common_deadline")

    def _record(self, event_kind, **fields):
        value = {"controller_event": event_kind, "at_monotonic": self.clock(), **fields}
        _encode(value, 128 * 1024)
        require(len(self.report["events"]) < 256, "controller_event_count")
        self.engine.log.append(value)
        self.report["events"].append(value)

    def _callback(self, name, *args, deadline=None):
        cutoff = self.engine.work_end if deadline is None else deadline
        self._tick(cutoff)
        value = getattr(self.callbacks, name)(*args)
        self._tick(cutoff)
        return value

    def _call(self, arguments, deadline=None, *, cleanup=False):
        cutoff = self.engine.end if cleanup else self.engine.work_end
        if deadline is not None:
            cutoff = min(cutoff, deadline)
        self._tick(cutoff)
        # Keep the engine's bounded reap inside a shorter admission/cleanup cap.
        seconds = min(3, cutoff - self.clock() - 1.05)
        require(seconds > 0, "insufficient_owned_Docker_call_budget")
        result = self.engine.call(arguments, seconds=seconds, cleanup=cleanup, response_cap=INSPECT_CAP)
        self._tick(cutoff)
        require(type(result) is dict and type(result.get("exit_code")) is int
                and type(result.get("stdout")) is bytes and type(result.get("stderr")) is bytes,
                "actual_Docker_result_shape")
        return result

    def _json(self, result):
        require(result["exit_code"] == 0 and not result["stderr"], "owned_inspect_result")
        raw = result["stdout"]
        require(0 < len(raw) <= INSPECT_CAP, "owned_inspect_262144_byte_cap")
        value = json.loads(raw, object_pairs_hook=_unique,
                           parse_constant=lambda _: (_ for _ in ()).throw(Refused("nonfinite_inspect_JSON")))
        require(type(value) is dict, "single_owned_inspect_object")
        return value, {"raw_bytes": len(raw), "raw_sha256": hashlib.sha256(raw).hexdigest()}

    def _absence(self, resource, reference, result, deadline):
        require(result["exit_code"] == 1 and result["stdout"] == b"\n"
                and 0 < len(result["stderr"]) <= INSPECT_CAP, "absence_not_proven_by_Docker_result")
        value = self._callback("classify_absence", resource, reference, result, deadline=deadline)
        require(type(value) is dict and value.get("absent") is True
                and value.get("resource") == resource and value.get("reference") == reference
                and value.get("classification") == "exact_no_such", "exact_absence_classifier_required")
        self._record("exact_owned_reference_absent", resource=resource, reference=reference,
                     stderr_bytes=len(result["stderr"]),
                     stderr_sha256=hashlib.sha256(result["stderr"]).hexdigest())

    def _inspect_args(self, resource, reference):
        if resource == "container":
            return ["container", "inspect", "--size", "--format", "{{json .}}", reference]
        projection = IMAGE_PROJECTION if resource == "image" else "{{json .}}"
        return [resource, "inspect", "--format", projection, reference]

    def _require_absent(self, resource, reference, deadline, *, cleanup=False):
        result = self._call(self._inspect_args(resource, reference), deadline, cleanup=cleanup)
        self._absence(resource, reference, result, deadline)

    def _image(self, deadline, *, cleanup=False):
        value, measured = self._json(self._call(self._inspect_args("image", self.image_id),
                                               deadline, cleanup=cleanup))
        require(validate_empty_image(self.identity, value) == self.image_id
                and value["Size"] == self.image_size, "same_owned_empty_image_before_mutation")
        self._record("owned_image_inspected", image_id=self.image_id, **measured)
        return value

    def _volume(self, kind, deadline, *, cleanup=False):
        value, measured = self._json(self._call(self._inspect_args("volume", self.identity.name(kind)),
                                               deadline, cleanup=cleanup))
        validate_volume(self.identity, kind, value)
        self._record("owned_volume_inspected", kind=kind, **measured)
        return value

    def _inspect(self, kind, deadline, *, cleanup=False, recover=False):
        row = self.containers[kind]
        reference = row["id"] or row["name"]
        require(row["id"] is not None or (recover and row["create_attempted"]),
                "container_inspect_requires_actual_owned_ID")
        actual, measured = self._json(self._call(self._inspect_args("container", reference),
                                                deadline, cleanup=cleanup))
        config = actual.get("Config", {})
        require(_digest(actual.get("Id")) and actual.get("Name") == "/" + row["name"]
                and actual.get("Image") == self.image_id
                and config.get("Labels") == self.identity.labels(kind)
                and config.get("Image") == self.image_id and config.get("Cmd") == row["spec"]["command"],
                "exact_owned_container_before_mutation")
        require(row["id"] is None or actual["Id"] == row["id"], "owned_container_ID_changed")
        require(type(actual.get("SizeRw")) is int and actual["SizeRw"] >= 0,
                "actual_owned_container_SizeRw_required")
        row["id"] = actual["Id"]
        row["size_rw"], row["inspect_bytes"] = actual["SizeRw"], measured["raw_bytes"]
        self._record("owned_container_inspected", kind=kind, container_id=row["id"],
                     SizeRw=actual["SizeRw"], **measured)
        if reference != row["id"]:
            # Name recovery is not the final ID-bound observation.
            return self._inspect(kind, deadline, cleanup=cleanup)
        return actual, measured

    def _validate(self, kind, phase, running, deadline, *, start_fence=False):
        actual, measured = self._inspect(kind, deadline)
        row = self.containers[kind]
        created = start_fence and _start_state(actual, "created", False)
        try:
            proof = container_checks.validate(self.identity, kind, self.image_id,
                                              row["spec"]["command"], row["spec"]["readonly_binds"],
                                              actual, phase, running=False if created else running)
            if start_fence:
                require(created or _start_state(actual, "running", True),
                        "actual_start_readiness_state")
        except Refused as error:
            if str(error) == "actual_container_command":
                try:
                    diagnostic = _command_failure_diagnostic(
                        self.identity, self.image_id, row["spec"]["command"], actual)
                except Exception:
                    diagnostic = {"schema": "ironleaf-container-command-failure-v1",
                                  "omitted": "diagnostic_projection_failed"}
                self.report.setdefault("actual_container_command_diagnostic", diagnostic)
            if str(error) in ("actual_container_state", "actual_start_readiness_state"):
                try:
                    diagnostic = _state_failure_diagnostic(actual, running)
                except Exception:
                    diagnostic = {"schema": "ironleaf-container-state-failure-v1",
                                  "omitted": "diagnostic_projection_failed"}
                self.report.setdefault("actual_container_state_diagnostic", diagnostic)
            raise
        row["phase"] = phase
        self._record("selected_container_contract_pass", **proof)
        return actual, measured

    def _account(self, purpose, deadline):
        rows = [self.containers[kind] for kind in ("stage", "capture") if kind in self.containers]
        live = [row for row in rows if not row["absent"]]
        observed = [row for row in live if row["size_rw"] is not None]
        basis = {"image_size": self.image_size,
                 "container_size_rw": [row["size_rw"] for row in observed],
                 "create_argv_bytes": [row["argv_bytes"] for row in rows],
                 "inspect_response_bytes": [row["inspect_bytes"] for row in observed],
                 "mountpoint_nodes": [row["mount_nodes"] for row in rows]}
        context = {"purpose": purpose, "deadline": deadline,
                   "source_scope": self.identity.source_scope, "run_token": self.identity.token,
                   "image_id": self.image_id,
                   "container_ids": [row["id"] for row in live if row["id"] is not None],
                   "volume_names": [row["name"] for row in self.volumes.values() if not row["absent"]],
                   "observed_basis": basis}
        result = self._callback("accounting", context, deadline=deadline)
        require(type(result) is dict and type(result.get("control_file_allocated_bytes")) is int
                and result["control_file_allocated_bytes"] >= 0, "actual_control_allocation_callback")
        charged = control_accounting.charge(
            control_file_allocated_bytes=result["control_file_allocated_bytes"], **basis)
        self.report["latest_control_accounting"] = charged
        # This record itself is collected by the next check; reserve one full
        # maximum controller-record allocation before allowing this append.
        require(charged["control_charged_bytes"] + 128 * 1024 <= charged["control_cap_bytes"],
                "control_accounting_record_headroom")
        self._record("control_accounted", purpose=purpose,
                     control_charged_bytes=charged["control_charged_bytes"])
        return charged

    def _spec(self, value, kind):
        require(type(value) is dict and value.get("source_scope") == self.identity.source_scope,
                "source_bound_" + kind + "_specification")
        command, binds = value.get("command"), value.get("readonly_binds")
        require(type(command) is list and len(command) == 6 and type(command[5]) is str
                and _digest(value.get("capsule_sha256"))
                and hashlib.sha256(command[5].encode("utf-8")).hexdigest() == value["capsule_sha256"]
                and type(binds) is list and all(type(row) in (tuple, list) and len(row) == 2
                                               for row in binds), "pinned_" + kind + "_capsule_specification")
        require(type(value.get("provider_view")) is dict
                and _digest(value.get("provider_view_sha256")), "explicit_" + kind + "_provider_view")
        provider_bytes = _encode(value["provider_view"], MIB)
        require(hashlib.sha256(provider_bytes).hexdigest() == value["provider_view_sha256"],
                "canonical_" + kind + "_provider_view_binding")
        args = create_args(self.identity, kind, self.image_id, command, binds)
        argv_bytes = sum(len(part.encode("utf-8")) + 1 for part in self.engine.argv(args))
        require(argv_bytes <= 262144, "full_create_encoded_argv_cap")
        destinations = [row[1] for row in binds]
        destinations += (["/staging/archive", "/staging/runtime", "/staging/jar"] if kind == "stage"
                         else ["/reference-jdk", "/reference-artifact", "/world", "/tmp", "/exports"])
        destinations += ["/dev/mqueue"]
        nodes = set()
        for destination in destinations:
            parts = destination.split("/")[1:]
            nodes.update("/" + "/".join(parts[:end]) for end in range(1, len(parts) + 1))
        require(len(nodes) <= 128, "finite_mountpoint_nodes")
        self.report.setdefault("provider_view_sha256", {})[kind] = value["provider_view_sha256"]
        self.containers[kind] = {"name": self.identity.name(kind), "id": None,
                                 "spec": value, "args": args, "argv_bytes": argv_bytes,
                                 "mount_nodes": len(nodes), "size_rw": None, "inspect_bytes": None,
                                 "phase": kind + ("-full" if kind == "stage" else "-overlap"),
                                 "create_attempted": False, "remove_attempted": False,
                                 "stop_attempted": False, "absent": False, "attachment": None}

    def _create(self, kind, deadline):
        row = self.containers[kind]
        self._require_absent("container", row["name"], deadline)
        self._image(deadline)
        for volume in (("archive", "runtime", "jar") if kind == "stage" else ("runtime", "jar", "world")):
            self._volume(volume, deadline)
        self._account("before_" + kind + "_create", deadline)
        row["create_attempted"] = True  # Lost response is still an owned intent requiring cleanup.
        result = self._call(row["args"], deadline)
        require(result["exit_code"] == 0 and not result["stderr"], "owned_container_create_result")
        raw_id = result["stdout"]
        require(len(raw_id) == 65 and raw_id[-1:] == b"\n", "exact_create_ID_response")
        container_id = raw_id[:-1].decode("ascii")
        require(_digest(container_id), "actual_created_container_ID")
        row["id"] = container_id
        self._validate(kind, row["phase"], False, deadline)
        self._account("after_" + kind + "_create", deadline)

    def _attach(self, kind, deadline):
        row = self.containers[kind]
        self._validate(kind, row["phase"], False, deadline)
        self._account("before_" + kind + "_start", deadline)
        row["attachment"] = self.engine.attach(row["id"], kind)
        self._await_running(kind, deadline)
        self._tick(deadline)
        return row["attachment"]

    def _await_running(self, kind, deadline):
        # Popen proves an owned CLI child, not completion of Docker's start API.
        # These probes never start again or send any input. A safe created
        # observation passes all existing stopped guards but cannot admit I/O.
        cutoff = min(deadline, self.engine.work_end, self.clock() + 2.0)
        actual = None
        try:
            for attempt in range(8):
                self._tick(cutoff)
                actual, _ = self._validate(kind, self.containers[kind]["phase"], True,
                                           cutoff, start_fence=True)
                if actual["State"]["Running"] is True:
                    return
                require(attempt < 7, "start_readiness_probe_limit")
                self._tick(cutoff)
                time.sleep(min(0.2, max(0.0, cutoff - self.clock())))
        except Refused as error:
            if (str(error) in ("start_readiness_probe_limit", "controller_common_deadline")
                    and actual is not None and "actual_container_state_diagnostic" not in self.report):
                try:
                    diagnostic = _state_failure_diagnostic(actual, True)
                except Exception:
                    diagnostic = {"schema": "ironleaf-container-state-failure-v1",
                                  "omitted": "diagnostic_projection_failed"}
                diagnostic["observation"] = "last_successful_start_probe"
                self.report["actual_container_state_diagnostic"] = diagnostic
            raise

    def _write(self, kind, data, deadline, purpose):
        row = self.containers[kind]
        self._validate(kind, row["phase"], True, deadline)
        self._account("before_" + purpose, deadline)
        row["attachment"].write_control(data, deadline)
        self._tick(deadline)
        self._account("after_" + purpose, deadline)

    def _update(self, kind, phase, deadline):
        row = self.containers[kind]
        self._validate(kind, row["phase"], True, deadline)
        self._account("before_" + phase, deadline)
        result = self._call(resource_update_args(row["id"], phase), deadline)
        require(result["exit_code"] == 0 and not result["stderr"], "owned_resource_update_result")
        self._validate(kind, phase, True, deadline)
        self._account("after_" + phase, deadline)

    def _advance(self, evidence):
        self.report["phase"] = self.handoff.advance(evidence)
        self._record("handoff_advanced", phase=self.handoff.phase)

    def _terminal(self, kind, deadline, *, cleanup=False, successful=True):
        actual, _ = self._inspect(kind, deadline, cleanup=cleanup)
        state = actual.get("State", {})
        require(state.get("Running") is False and state.get("Paused") is False
                and state.get("Restarting") is False and type(state.get("Pid")) is int
                and state["Pid"] == 0, "owned_container_not_proven_stopped")
        if successful:
            require(type(state.get("ExitCode")) is int and state["ExitCode"] == 0
                    and state.get("OOMKilled") is False and not state.get("Error"),
                    "owned_container_terminal_exit0_required")
        return actual

    def _children_stopped(self):
        return all(record.get("reaped") is True and record.get("group_absent") is True
                   for _, record in self.engine.active)

    def _remove_container(self, kind, deadline, *, cleanup=False, successful=True):
        row = self.containers[kind]
        self._terminal(kind, deadline, cleanup=cleanup, successful=successful)
        attachment = row["attachment"]
        require(attachment is None or (attachment.record.get("reaped") is True
                                      and attachment.record.get("group_absent") is True),
                "owned_attach_must_be_reaped_before_remove")
        require(not row["remove_attempted"], "no_container_remove_retry")
        self._account("before_" + kind + "_remove", deadline)
        row["remove_attempted"] = True
        result = self._call(["container", "rm", row["id"]], deadline, cleanup=cleanup)
        require(result["exit_code"] == 0 and not result["stderr"], "owned_container_remove_result")
        self._require_absent("container", row["id"], deadline, cleanup=cleanup)
        self._require_absent("container", row["name"], deadline, cleanup=cleanup)
        row["absent"] = True
        self._account("after_" + kind + "_remove", deadline)

    def _remove_storage(self, deadline, *, cleanup=False):
        require(all(row["absent"] or not row["create_attempted"] for row in self.containers.values())
                and self._children_stopped(), "containers_and_owned_children_before_storage_cleanup")
        for kind in reversed(VOLUME_KINDS):
            row = self.volumes.get(kind)
            if row is None or row["absent"]:
                continue
            if row["remove_attempted"]:
                self._require_absent("volume", row["name"], deadline, cleanup=cleanup)
                row["absent"] = True
                continue
            self._volume(kind, deadline, cleanup=cleanup)
            self._account("before_" + kind + "_volume_remove", deadline)
            row["remove_attempted"] = True
            result = self._call(["volume", "rm", row["name"]], deadline, cleanup=cleanup)
            require(result["exit_code"] == 0 and not result["stderr"], "owned_volume_remove_result")
            self._require_absent("volume", row["name"], deadline, cleanup=cleanup)
            row["absent"] = True
            self._account("after_" + kind + "_volume_remove", deadline)
        if not self.image_removed:
            if not self.image_remove_attempted:
                self._image(deadline, cleanup=cleanup)
                self._account("before_owned_image_remove", deadline)
                self.image_remove_attempted = True
                result = self._call(["image", "rm", self.image_id], deadline, cleanup=cleanup)
                require(result["exit_code"] == 0 and not result["stderr"], "owned_image_remove_result")
            self._require_absent("image", self.image_id, deadline, cleanup=cleanup)
            self._require_absent("image", self.identity.name("image") + ":owned", deadline, cleanup=cleanup)
            self.image_removed = True
            self._account("after_owned_image_remove", deadline)

    def _export_evidence(self, event):
        try:
            self.report["capture_terminal_event"] = _terminal_event_diagnostic(event)
        except Exception:
            # An auxiliary projection must not replace the original refusal.
            self.report["capture_terminal_event"] = {"diagnostic_unavailable": True}
        require(event.get("event") == "exports_ready" and _digest(event.get("manifest_sha256")),
                "exports_ready_manifest_binding")
        proof = event.get("writer_proof")
        require(type(proof) is dict and set(proof) == {"jvm_exit_code", "other_processes", "all_children_reaped"}
                and type(proof["jvm_exit_code"]) is int and proof["jvm_exit_code"] == 0
                and type(proof["other_processes"]) is list and not proof["other_processes"]
                and proof["all_children_reaped"] is True, "strict_export_writer_quiescence")
        responses = event.get("console_responses")
        commands = self.callbacks.console_protocol.COMMANDS
        require(type(responses) is list and len(responses) == len(commands), "all_eight_command_responses")
        previous_tick = None
        for command, row in zip(commands, responses):
            require(type(row) is dict and row.get("command") == command, "fixed_console_command_order")
            if "gametime_observed" in row:
                tick = row["gametime_observed"]
                require(type(tick) is int and 0 <= tick < 2**63
                        and (previous_tick is None or tick >= previous_tick), "actual_monotone_console_ticks")
                text, previous_tick = "The game time is " + str(tick) + " tick(s)", tick
            else:
                text = row.get("help_observed", row.get("response_observed"))
            require(type(text) is str and len(text.encode("utf-8")) <= 16384
                    and "\r" not in text and "\n" not in text, "bounded_actual_console_response")
            found = self.callbacks.console_protocol.semantic(command, "[host] [Server thread/INFO]: System chat: " + text)
            require(type(found) is dict and row == {"command": command, **found},
                    "original_console_semantics_required")
        missing = event.get("missing_raw_paths")
        require(type(event.get("raw_files")) is int and 0 <= event["raw_files"] <= len(RAW_EXPORT_PATHS)
                and type(event.get("logical_export_bytes")) is int
                and 0 < event["logical_export_bytes"] <= 13 * MIB
                and type(missing) is list and len(missing) <= len(RAW_EXPORT_PATHS)
                and all(type(path) is str and path in RAW_EXPORT_PATHS for path in missing)
                and len(set(missing)) == len(missing)
                and event["raw_files"] + len(missing) == len(RAW_EXPORT_PATHS),
                "bounded_partial_export_counts")

    def _destination(self):
        require(not os.path.lexists(self.export_tar), "exclusive_export_destination_exists")
        parent = self.export_tar.parent
        value = parent.lstat()
        require(stat.S_ISDIR(value.st_mode) and value.st_uid == os.geteuid()
                and value.st_mode & 0o777 == 0o700, "fresh_private_owned_export_parent")
        for ancestor in (parent, *parent.parents):
            require(stat.S_ISDIR(ancestor.lstat().st_mode), "export_parent_symlink_or_nondirectory")

    def _work(self):
        end = self.engine.work_end
        self._destination()
        self._image(end)
        self._account("initial", end)
        for kind in VOLUME_KINDS:
            name = self.identity.name(kind)
            self._require_absent("volume", name, end)
            self._account("before_" + kind + "_volume_create", end)
            self.volumes[kind] = {"name": name, "create_attempted": True,
                                  "remove_attempted": False, "absent": False}
            result = self._call(volume_create_args(self.identity, kind), end)
            require(result["exit_code"] == 0 and not result["stderr"]
                    and result["stdout"] == (name + "\n").encode("ascii"), "owned_volume_create_result")
            self._volume(kind, end)
            self._account("after_" + kind + "_volume_create", end)
        stage_spec = self._callback("stage_spec")
        self._spec(stage_spec, "stage")
        provider_frame = _encode({"provider_view": stage_spec["provider_view"]}, MIB,
                                 prefix=b"PROVIDER ", newline=True)
        self._create("stage", end)
        stage = self._attach("stage", end)
        self._write("stage", provider_frame, end, "stage_PROVIDER")
        blocked = stage.event(end, limit=128 * 1024)
        require(blocked.get("event") == "stage_blocked" and blocked.get("runtime_invoked") is False
                and blocked.get("network_used_in_container") is False
                and blocked.get("provider_view_sha256") == stage_spec["provider_view_sha256"],
                "stage_blocked_without_runtime")
        stage_proof = validate_provider_receipt(blocked.get("provider_view_proof"),
            stage_spec["provider_view"], stage_spec["provider_view_sha256"])
        self.report.setdefault("provider_view_proofs", {})["stage"] = stage_proof
        self._validate("stage", "stage-full", True, end)
        self._account("before_official_artifact_stream", end)
        artifact = self._callback("send_artifacts", stage, end)
        self._account("after_official_artifact_stream", end)
        ready = stage.event(end, limit=MIB)
        require(ready.get("event") == "stage_ready" and type(ready.get("report")) is dict,
                "stage_ready_bounded_report")
        validated = self._callback("validate_stage", {"stage_blocked": blocked,
                                                      "stage_ready": ready, "artifact_receipt": artifact})
        require(type(validated) is dict and validated.get("stage_validated") is True
                and validated.get("source_scope") == self.identity.source_scope
                and type(validated.get("jre_manifest")) is dict
                and _digest(validated.get("jre_manifest_sha256")), "explicit_validated_staged_JRE")
        provider = self._callback("augment_provider", validated)
        require(type(provider) is dict and provider.get("provider_augmented") is True
                and provider.get("source_scope") == self.identity.source_scope, "qualified_final_provider_augmentation")
        self._account("after_provider_augmentation", end)
        self._advance("stage-artifacts-and-idle-verified")
        self._update("stage", "stage-idle", end)
        self._advance("stage-reduced-limits-inspected")
        spec = self._callback("capture_spec", validated, provider)
        self._spec(spec, "capture")
        binding = {"jre_manifest": validated["jre_manifest"], "provider_view": spec["provider_view"]}
        require(spec.get("binding") == binding
                and spec.get("jre_manifest_sha256") == validated["jre_manifest_sha256"]
                and _digest(spec.get("receipt_sha256")), "capture_capsule_final_binding")
        bind_frame = _encode(binding, MIB, prefix=b"BIND ", newline=True)
        binding_context = {"source_scope": self.identity.source_scope, "run_token": self.identity.token,
                           "receipt_sha256": spec["receipt_sha256"],
                           "jre_manifest_sha256": spec["jre_manifest_sha256"],
                           "provider_view_sha256": spec["provider_view_sha256"]}
        consent = self._callback("consent", binding_context)
        require(type(consent) is dict and consent.get("consent_validated") is True
                and type(consent.get("receipt")) is dict, "explicit_validated_human_consent_required")
        receipt = consent["receipt"]
        receipt_bytes = _encode(receipt, 4096)
        require(hashlib.sha256(receipt_bytes).hexdigest() == spec["receipt_sha256"]
                and receipt.get("source_scope_sha256") == self.identity.source_scope
                and receipt.get("run_token") == self.identity.token
                and receipt.get("human_eula_acceptance") is True
                and receipt.get("human_run_consent") is True, "source_bound_validated_consent_digest")
        self._create("capture", end)
        # The one window also covers attach/readiness, before the helper can
        # begin waiting for BIND. Probes and callbacks never reset this clock.
        self.admit_deadline = min(end, self.clock() + 10)
        admit_end = self.admit_deadline
        capture = self._attach("capture", admit_end)
        self._write("capture", bind_frame, admit_end, "capture_BIND")
        capture_blocked = capture.event(admit_end, limit=4096)
        expected = {"event": "capture_blocked", "source_scope": self.identity.source_scope,
                    "receipt_sha256": spec["receipt_sha256"],
                    "jre_manifest_sha256": spec["jre_manifest_sha256"],
                    "provider_view_sha256": spec["provider_view_sha256"], "runtime_invoked": False,
                    "provider_view_proof": capture_blocked.get("provider_view_proof")}
        require(capture_blocked == expected and capture_blocked.get("runtime_invoked") is False,
                "capture_blocked_exact_pre_runtime_binding")
        capture_proof = validate_provider_receipt(capture_blocked.get("provider_view_proof"),
            spec["provider_view"], spec["provider_view_sha256"])
        self.report.setdefault("provider_view_proofs", {})["capture"] = capture_proof
        require(self._callback("validate_capture_blocked", capture_blocked, binding_context,
                               deadline=admit_end) is True, "independent_capture_blocked_validation")
        self._validate("capture", "capture-overlap", True, admit_end)
        self._advance("capture-blocked-readonly-mounts-inspected")
        self._write("stage", b"EXIT\n", admit_end, "stage_EXIT")
        require(stage.finish(admit_end) == 0, "stage_terminal_exit0")
        self._tick(admit_end)
        self._remove_container("stage", admit_end)
        self._advance("stage-exited-reaped-removed-absence-verified")
        self._update("capture", "capture-full", admit_end)
        self._advance("capture-full-limits-inspected")
        self._validate("capture", "capture-full", True, admit_end)
        self._account("immediately_before_ADMIT", admit_end)
        # Even if the bounded write completes at the end of this window, the
        # transmitted floor cannot extend past the common work deadline.
        remaining = min(270, math.floor(end - admit_end) - 1)
        require(remaining >= 45, "at_least45_seconds_before_runtime_admission")
        admit = _encode({"receipt": receipt, "remaining_work_seconds": remaining}, 4608,
                        prefix=b"ADMIT ", newline=True)
        # No intervening callback or Docker query after the floor measurement.
        capture.write_control(admit, admit_end)
        self._tick(admit_end)
        self._advance("one-source-bound-consent-sent")
        self._account("after_ADMIT", end)
        event = capture.event(end, limit=128 * 1024)
        self._export_evidence(event)
        self._advance("java-exit0-all-writers-reaped-private-pids-quiescent")
        self._validate("capture", "capture-full", True, end)
        self._account("before_bounded_export_copy", end)
        self._destination()
        copied = self.engine.copy_export(self.containers["capture"]["id"], self.export_tar, end)
        self._tick(end)
        self._account("after_bounded_export_copy", end)
        verified = self._callback("verify_tar", self.export_tar, event["manifest_sha256"], end)
        require(type(verified) is dict and verified.get("manifest_sha256") == event["manifest_sha256"]
                and type(verified.get("tar_regular_files")) is int
                and verified["tar_regular_files"] == event["raw_files"] + 1
                and verified.get("missing_raw_paths") == event["missing_raw_paths"],
                "reused_export_verifier_manifest_match")
        _encode(verified, 128 * 1024)
        self.report["export"] = {"tar": str(self.export_tar), "transfer": copied,
                                 "verification": verified, "writer_proof": event["writer_proof"],
                                 "console_responses": event["console_responses"]}
        self._write("capture", ("COPIED " + event["manifest_sha256"] + "\n").encode("ascii"),
                    end, "COPIED_manifest_acknowledgement")
        self._advance("bounded-export-hash-copied-and-acknowledged")
        finished = capture.event(end, limit=4096)
        require(finished == {"event": "finished", "manifest_sha256": event["manifest_sha256"]},
                "exact_finished_export_manifest")
        require(capture.finish(end) == 0, "capture_terminal_exit0")
        self._tick(end)
        cleanup_end = min(self.engine.end, self.clock() + 20)
        self._remove_container("capture", cleanup_end, cleanup=True)
        self._advance("capture-reaped-removed-absence-verified")
        self._remove_storage(cleanup_end, cleanup=True)
        self._advance("owned-volumes-and-image-cleanup-absence-verified")

    def _cleanup(self):
        """Bounded best effort for journaled objects only; never delete host logs."""
        deadline = min(self.engine.end, self.clock() + 20)
        self.cleanup_deadline = deadline

        def attempt(label, action):
            try:
                self._tick(deadline)
                action()
                return True
            except BaseException as error:
                self.report["cleanup_errors"].append({"step": label,
                                                      "error": str(error)[:1024]})
                return False

        prepared = attempt("restore_same_outer_cleanup_watchdog",
                           lambda: self._callback("prepare_cleanup", deadline=deadline))
        if not prepared:
            self.report["owned_children_stopped"] = self._children_stopped()
            return
        attempt("registered_owned_child_cleanup", self.engine.cleanup_children)
        for kind in ("capture", "stage"):
            row = self.containers.get(kind)
            if row is None or not row["create_attempted"] or row["absent"]:
                continue

            def cleanup_container(kind=kind, row=row):
                if row["remove_attempted"]:
                    require(row["id"] is not None, "lost_remove_without_actual_ID")
                    self._require_absent("container", row["id"], deadline, cleanup=True)
                    self._require_absent("container", row["name"], deadline, cleanup=True)
                    row["absent"] = True
                    return
                actual, _ = self._inspect(kind, deadline, cleanup=True, recover=True)
                state = actual.get("State", {})
                require(type(state.get("Running")) is bool, "cleanup_actual_running_state")
                if state["Running"]:
                    require(not row["stop_attempted"], "no_owned_stop_retry")
                    self._account("before_cleanup_" + kind + "_stop", deadline)
                    row["stop_attempted"] = True
                    stopped = self._call(["container", "stop", "--time=2", row["id"]],
                                         deadline, cleanup=True)
                    require(stopped["exit_code"] == 0 and not stopped["stderr"], "owned_cleanup_stop_result")
                self._remove_container(kind, deadline, cleanup=True, successful=False)

            attempt("owned_" + kind + "_cleanup", cleanup_container)
        attempt("owned_storage_cleanup", lambda: self._remove_storage(deadline, cleanup=True))
        self.report["owned_children_stopped"] = self._children_stopped()
        self.report["owned_resources_absent"] = (self.image_removed
            and all(row["absent"] for row in self.volumes.values())
            and all(row["absent"] or not row["create_attempted"] for row in self.containers.values()))

    def run(self):
        """Return a bounded result; failure never promotes cleanup or partial data.

        Invoke at most once, only inside ROOT's explicit worker allocation and
        outer watchdog. A caught Exception becomes passed=False with retained
        log/TAR evidence. Cancellation BaseExceptions are re-raised after owned
        cleanup. No resource operation is retried after a lost mutation result.
        """
        require(not self.used, "single_controller_attempt_only")
        self.used = True
        cancelled = None
        try:
            self._work()
        except BaseException as error:
            self.report["failure"] = {"type": type(error).__name__, "reason": str(error)[:4096]}
            if not isinstance(error, Exception):
                cancelled = error
        finally:
            self._cleanup()
        try:
            self._tick(self.engine.end)
            self.report["final_Docker_metadata"] = self.engine.final_executable_metadata()
        except BaseException as error:
            self.report["cleanup_errors"].append({"step": "final_Docker_metadata", "error": str(error)[:1024]})
        self.report["passed"] = (self.report["failure"] is None and not self.report["cleanup_errors"]
                                 and self.handoff.phase == "complete"
                                 and self.report["owned_children_stopped"]
                                 and self.report["owned_resources_absent"])
        _encode(self.report, MIB)
        if cancelled is not None:
            raise cancelled
        return self.report
