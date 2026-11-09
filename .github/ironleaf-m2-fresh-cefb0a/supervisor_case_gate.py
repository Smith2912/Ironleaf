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
    'test_native_cases_mock.NativeDomainTests.test_loader_phnum_ascii_padding_preserves_mapping_guards',
    'test_native_cases_mock.LoaderRetentionTests.test_static_loader_rejection_codes_and_bounded_context',
    'test_native_cases_mock.LoaderRetentionTests.test_rejected_loader_retains_exact_raw_and_no_acceptance',
    'test_native_cases_mock.LoaderRetentionTests.test_valid_loader_uses_identical_emitted_and_parsed_bytes',
    'test_native_cases_mock.LoaderRetentionTests.test_loader_custody_refuses_before_transport_and_diagnostic_is_static',
    'test_native_cases_mock.LoaderRetentionTests.test_bounded_loader_descriptor_guards_and_close',
    'test_native_cases_mock.SealDiagnosticTests.test_observed_makefile_bound_is_role_specific',
    'test_native_cases_mock.SealDiagnosticTests.test_role_caps_boundaries_and_safe_failure_text',
    'test_native_cases_mock.SealDiagnosticTests.test_initial_refusal_precedes_read_and_closes_fd',
    'test_native_cases_mock.SealDiagnosticTests.test_success_metadata_and_remaining_snapshot_guards_unchanged',
    'test_native_cases_mock.SealDiagnosticTests.test_nine_provider_callers_and_system_tool_route',
    'test_native_cases_mock.SealDiagnosticTests.test_failure_keeps_receipt_schema_and_never_publishes_seal',
    'test_native_cases_mock.NativeDomainTests.test_manifest_matrix_and_exact_ignored_scope',
    'test_native_cases_mock.NativeDomainTests.test_loader_pid_path_init_and_unknown_grammar_refuse',
    'test_native_cases_mock.NativeDomainTests.test_dedicated_transport_cannot_be_forged_by_child_text',
    'test_native_cases_mock.NativeDomainTests.test_exact_native_list_and_run_reject_zero_extra_and_ignored',
    'test_native_cases_mock.NativeDomainTests.test_cargo_manifest_features_and_artifact_are_exact',
    'test_native_cases_mock.NativeDomainTests.test_native_domain_requires_dedicated_loader_and_exact_process',
    'test_native_cases_mock.NativeDomainTests.test_entry_is_compile_link_inspection_only',
    'test_native_cases_mock.NativeDomainTests.test_sealed_file_replacement_and_provider_drift_refuse',
    'test_native_cases_mock.NativeDomainTests.test_provider_archive_alias_and_version_cannot_be_header_only',
    'test_native_cases_mock.NativeDomainTests.test_native_profile_cannot_accept_default_receipt',
    'test_native_cases_mock.NativeDomainTests.test_nested_python_child_records_identity_exit_and_pipe_closure',
    'test_native_cases_mock.NativeDomainTests.test_native_orchestration_preserves_domains_before_final_strict_failure',
    "test_storage_settlement_mock.SettlementRegression.test_split_native_phase_order_is_required",
    "test_storage_settlement_mock.SettlementRegression.test_full_suite_rejects_empty_filtered_ignored_and_runtime_doctests",
    "test_storage_settlement_mock.SettlementRegression.test_work_budget_reserves_native_and_refuses_exhausted_groups",
    "test_focused_gate_mock.FocusedGateTests.test_package_manifest_feature_binding_is_exact",
    "test_focused_gate_mock.FocusedGateTests.test_every_case_must_pass_once",
    "test_isolated_focused_mock.IsolatedFocusedTests.test_real_isolated_interpreter_runs_adapter_with_mock_cargo",
    "test_storage_settlement_mock.SettlementRegression.test_actual_typecheck_uses_verified_source_manifest_with_owned_cwd",
    "test_launcher_mock.LauncherTests.test_supervisor_child_interpreter_flags_are_pinned_in_source",
    "test_launcher_mock.LauncherTests.test_workflow_launches_pinned_supervisor_with_isolated_python",
    "test_storage_settlement_mock.SettlementRegression.test_pinned_source_inventory_census_matches_bookend",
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


def check_mock_evidence(path, record, label="supervision-models"):
    raw = phase_bytes(path, record, label, "stderr")
    count = re.search(rb"(?m)^Ran ([0-9]+) tests? in [^\r\n]+\r?$", raw)
    if re.search(rb"(?im)\bskipped\b", raw) or count is None or int(count[1]) < 88:
        raise InvalidLog("synthetic tests missing, skipped or insufficient")
    if not re.search(rb"(?m)^OK\r?$", raw):
        raise InvalidLog("synthetic test summary not successful")
    for name in REQUIRED_SMOKES:
        line = re.compile(rb"(?m)^test_[^\r\n]+ \(" + re.escape(name.encode("ascii")) + rb"\) \.\.\. ok\r?$")
        if len(line.findall(raw)) != 1:
            raise InvalidLog("missing or duplicate required POSIX smoke: " + name)
