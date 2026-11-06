"""Raw case-evidence bridge; never establishes source/binary provenance."""
import hashlib
import os
import stat
import re
from log_acceptance import MAX_BYTES, InvalidLog, accept


def phase_bytes(path, record, label, stream):
    if (not isinstance(record, dict) or record.get("label") != label or
            record.get("exit") != 0 or record.get("stop_confirmed") is not True or
            record.get("reader_eof") != {"stdout": True, "stderr": True} or
            record.get("readers_closed") is not True or record.get("outputs_closed") is not True or
            any(record.get(k) for k in ("primary_failure", "stop_failure", "log_finalization_failure"))):
        raise InvalidLog("missing phase closure")
    meta = record.get("logs", {}).get(stream, {})
    size, digest = meta.get("bytes"), meta.get("sha256")
    if type(size) is not int or not 0 < size <= MAX_BYTES or not isinstance(digest, str):
        raise InvalidLog("invalid recorded log metadata")
    flags = os.O_RDONLY | getattr(os, "O_NOFOLLOW", 0)
    fd = os.open(path, flags)
    try:
        info = os.fstat(fd)
        if not stat.S_ISREG(info.st_mode) or info.st_size != size:
            raise InvalidLog("raw log identity/size mismatch")
        with os.fdopen(fd, "rb", closefd=False) as handle:
            raw = handle.read(MAX_BYTES + 1)
    finally:
        os.close(fd)
    if len(raw) != size or hashlib.sha256(raw).hexdigest() != digest:
        raise InvalidLog("raw log digest mismatch")
    return raw


def check_case_evidence(path, record, required):
    return accept(phase_bytes(path, record, "storage-tests", "stdout"), required)


REQUIRED_SMOKES = (
    "test_focused_gate_mock.FocusedGateTests.test_structured_codes_never_emit_unknown_fields_or_prose",
    "test_focused_gate_mock.FocusedGateTests.test_uncoded_errors_report_only_fixed_category_and_inventory_location",
    "test_focused_gate_mock.FocusedGateTests.test_discovery_failure_emits_only_bounded_redacted_diagnostics",
    "test_storage_settlement_mock.SettlementRegression.test_actual_main_pass_and_late_clippy_failure_parse",
    "test_phase_order_mock.PhaseOrderTests.test_check_focused_clippy_format_and_pass_after_loop",
    "test_phase_order_mock.PhaseOrderTests.test_bookend_census_matches_unique_source_inventory",
    "test_phase_order_mock.PhaseOrderTests.test_all_affected_files_match_pinned_inventory",
    "test_phase_order_mock.PhaseOrderTests.test_actual_bookend_accepts_pinned_count_and_refuses_stale_count",
    "test_isolated_focused_mock.IsolatedFocusedTests.test_real_isolated_interpreter_runs_adapter_with_mock_cargo",
    "test_posix_owned_run_mock.OwnedRunTests.test_focused_list_overflow_stops_owned_group",
    "test_posix_owned_run_mock.OwnedRunTests.test_zero_exit_actual_group_eof_and_raw_gate",
    "test_posix_owned_run_mock.OwnedRunTests.test_batched_adapter_owned_group_and_raw_gate",
    "test_posix_owned_run_mock.OwnedRunTests.test_shared_console_cap_fails_and_group_stops",
    "test_posix_owned_run_mock.OwnedRunTests.test_late_owned_writer_after_marker_is_rejected",
    "test_log_draft_mock.AdapterTests.test_signal_requires_external_group_cleanup",
    "test_log_draft_mock.SupervisorGateTests.test_late_descendant_output_after_end_is_rejected",
    "test_launcher_mock.LauncherTests.test_verify_then_reject_tamper_and_manifest_change",
    "test_launcher_mock.LauncherTests.test_reject_duplicate_and_path_escape",
    "test_launcher_mock.LauncherTests.test_reject_symlink_fifo_and_extra_entry",
)


def check_mock_evidence(path, record):
    raw = phase_bytes(path, record, "supervision-models", "stderr")
    if re.search(rb"(?im)\bskipped\b", raw) or not re.search(rb"(?m)^Ran ([5-9][0-9]|[1-9][0-9]{2,}) tests? in [^\r\n]+\r?$", raw):
        raise InvalidLog("synthetic tests missing, skipped or insufficient")
    if not re.search(rb"(?m)^OK\r?$", raw):
        raise InvalidLog("synthetic test summary not successful")
    for name in REQUIRED_SMOKES:
        line = re.compile(rb"(?m)^test_[^\r\n]+ \(" + re.escape(name.encode("ascii")) + rb"\) \.\.\. ok\r?$")
        if len(line.findall(raw)) != 1:
            raise InvalidLog("missing or duplicate required POSIX smoke: " + name)
