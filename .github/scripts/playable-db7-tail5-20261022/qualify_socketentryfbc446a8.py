#!/usr/bin/env python3
"""LOCAL DRAFT: invoke only through the separately approved one-job workflow."""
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

COMMIT = 'db7be4f0d55b57b85b3513e95a4d44a106958ab3'
TREE = '99c10b4adf9fee2076922ba0be988906ec26ec16'
MIB = 1024**2
TOTAL, EVIDENCE, FLOOR = 8192*MIB, 32*MIB, 512*MIB
WALL = "diagnostic_connection::railway60_tests::railway_real_sixty_seconds_supported_actions_and_graceful_deadline"
STACK_REGRESSION = 'session_custody::resource_hand_tests::resource_yard_tests::resource_stack_capacity_yard_tests::held_item_placement_yard_tests::unix_offhand_placement_checkpoint_reopen_and_failed_checkpoint_retain_full_owner_and_fence'
ADDITIONAL_REQUIRED_NAMES = {'workspace': ['survival_session::controlled_connection_tests::resident_borrow_rejects_wrong_identity_and_freeze_without_extracting_owner', 'survival_session::controlled_connection_tests::framed_empty_inventory_earns_both_pickaxes_builds_and_reconnects_same_resident', 'survival_session::controlled_connection_tests::framed_refusal_replay_and_future_state_resync_without_model_mutation', 'survival_session::controlled_connection_tests::framed_eof_retains_table_and_cursor_then_recovery_only_withdraws_before_close', 'survival_session::controlled_connection_tests::framed_early_finish_without_delayed_policy_consumes_one_receipt_and_keeps_next_sequence_usable', 'survival_session::controlled_connection_tests::source_frozen_and_internal_preparation_faults_after_request_publish_nothing', 'survival_session::controlled_connection_tests::internal_delayed_harvest_tick_failure_keeps_pending_attempt_and_clock', 'survival_session::controlled_connection_tests::framed_partial_output_failure_keeps_committed_ground_item_for_reconnect_pickup', 'survival_session::controlled_connection_tests::framed_full_sixteen_entry_pipeline_preserves_one_earned_item_and_refuses_seventeenth', 'survival_session::controlled_connection_tests::framed_controlled_drag_left_right_inputs_offhand_duplicate_and_replayed_end', 'survival_session::controlled_connection_tests::framed_controlled_drag_table_preview_eof_unfinished_intent_and_recovery', 'survival_session::controlled_connection_tests::framed_controlled_drag_refusals_interruption_expiry_prediction_and_close_conserve', 'survival_session::controlled_connection_tests::framed_controlled_drag_partial_output_failure_reconnect_retains_exact_committed_distribution', 'survival_session::controlled_connection_tests::framed_controlled_drag_history_fifteen_sixteen_seventeen_and_failed_end_keep_earned_item', 'survival_session::controlled_connection_tests::framed_controlled_drag_source_variant_preserves_original_default_fixture', 'survival_session::controlled_connection_tests::framed_controlled_drag_five_over_three_keeps_literal_remainder', 'survival_session::controlled_connection_tests::framed_controlled_drag_earned_sixty_eight_planks_clips_without_redistribution', 'session_window::tests::fixed_policy_windows_preserve_original_instants_and_shorter_valid_duration', 'session_window::tests::future_origin_zero_auth_and_inverted_order_are_refused', 'session_window::tests::expired_policy_extension_and_missing_terminal_reserve_are_refused', 'session_window::tests::scheduler_conversion_refuses_overflow_instead_of_rebasing', 'named_octave_seed::tests::standard_short_md5_vectors_use_independent_literal_digests', 'named_octave_seed::tests::digest_halves_are_big_endian_with_high_bits_preserved', 'named_octave_seed::tests::bounded_labels_have_exact_ascii_and_bit_length', 'unadjusted_normal_construction::tests::named_child_accounting_includes_the_final_bound_one_word', 'unadjusted_normal_construction::tests::named_child_accounting_includes_an_actual_rejected_shuffle_word', 'every_supported_label_matches_independently_generated_digest_halves', 'adjacent_and_extreme_unsupported_indices_are_refused', 'corresponding_factory_words_are_xored_without_seed_upgrade', 'matching_factory_hash_normalizes_only_the_resulting_zero_child', 'zero_factory_is_raw_and_repeated_named_requests_are_pure', 'empty_plan_consumes_four_parent_words_and_no_other_credit', 'all_omitted_original_slots_still_take_the_two_factories', 'sparse_records_bind_original_slot_tags_and_octave_labels_independently', 'whole_name_budget_precedes_parent_budget_and_child_construction', 'exact_child_and_name_credits_succeed_without_borrowing_other_budgets', 'maximum_surplus_counters_are_debited_independently_without_overflow', 'partial_and_last_child_failures_roll_back_every_caller_field', 'retained_zero_negative_zero_and_underflow_amplitudes_still_construct_pairs', 'late_sampler_failure_preserves_parent_credits_and_prior_sampler', 'first_and_second_factories_and_wrong_shared_parent_are_distinguishable', 'maximum_records_use_sixty_four_named_requests_and_only_four_parent_words', 'every_publicly_constructible_plan_index_is_in_the_frozen_label_domain', 'assembly::controlled_reservation_tests::diagnostic_exact_47_updates_and_one_more_byte_keep_play_and_shutdown_reserved', 'assembly::controlled_reservation_tests::railway_exact_64_updates_and_one_more_byte_refuse_phase_borrowing', 'assembly::controlled_reservation_tests::configuration_groups_round_separately_with_recovery_health_and_finished_tails', 'assembly::controlled_reservation_tests::payload_zero_and_one_over_existing_maximum_are_rejected', 'assembly::controlled_reservation_tests::exact_byte_cap_still_needs_update_credit_and_one_over_fails_byte_credit', 'assembly::controlled_reservation_tests::configuration_total_and_both_checked_additions_reject_incoherent_or_overflowing_bounds', 'assembly::controlled_reservation_tests::railway_play_allowance_cannot_expand_bootstrap_or_diagnostic_credit'], 'native-session': ['survival_session::controlled_connection_tests::resident_borrow_rejects_wrong_identity_and_freeze_without_extracting_owner', 'survival_session::controlled_connection_tests::framed_empty_inventory_earns_both_pickaxes_builds_and_reconnects_same_resident', 'survival_session::controlled_connection_tests::framed_refusal_replay_and_future_state_resync_without_model_mutation', 'survival_session::controlled_connection_tests::framed_eof_retains_table_and_cursor_then_recovery_only_withdraws_before_close', 'survival_session::controlled_connection_tests::framed_early_finish_without_delayed_policy_consumes_one_receipt_and_keeps_next_sequence_usable', 'survival_session::controlled_connection_tests::source_frozen_and_internal_preparation_faults_after_request_publish_nothing', 'survival_session::controlled_connection_tests::internal_delayed_harvest_tick_failure_keeps_pending_attempt_and_clock', 'survival_session::controlled_connection_tests::framed_partial_output_failure_keeps_committed_ground_item_for_reconnect_pickup', 'survival_session::controlled_connection_tests::framed_full_sixteen_entry_pipeline_preserves_one_earned_item_and_refuses_seventeenth', 'survival_session::controlled_connection_tests::framed_controlled_drag_left_right_inputs_offhand_duplicate_and_replayed_end', 'survival_session::controlled_connection_tests::framed_controlled_drag_table_preview_eof_unfinished_intent_and_recovery', 'survival_session::controlled_connection_tests::framed_controlled_drag_refusals_interruption_expiry_prediction_and_close_conserve', 'survival_session::controlled_connection_tests::framed_controlled_drag_partial_output_failure_reconnect_retains_exact_committed_distribution', 'survival_session::controlled_connection_tests::framed_controlled_drag_history_fifteen_sixteen_seventeen_and_failed_end_keep_earned_item', 'survival_session::controlled_connection_tests::framed_controlled_drag_source_variant_preserves_original_default_fixture', 'survival_session::controlled_connection_tests::framed_controlled_drag_five_over_three_keeps_literal_remainder', 'survival_session::controlled_connection_tests::framed_controlled_drag_earned_sixty_eight_planks_clips_without_redistribution', 'survival_session::controlled_connection_tests::typed_release_open_and_retirement_failure_retain_complete_earned_custody_and_prior_result', 'survival_session::session_loop_borrowed_tests::actual_driver_cancel_retains_open_resident_then_quiescence_closes_and_releases', 'survival_session::session_loop_borrowed_tests::actual_driver_output_failure_returns_same_resident_and_preserves_refusal', 'survival_session::session_loop_borrowed_tests::actual_quiescence_output_failure_returns_resident_without_a_save_claim', 'survival_session::session_loop_borrowed_tests::shared_controlled_tail_stopped_before_play_releases_original_resident', 'survival_session::session_loop_borrowed_tests::shared_controlled_tail_output_failure_preserves_original_semantic_result', 'session_window::tests::fixed_policy_windows_preserve_original_instants_and_shorter_valid_duration', 'session_window::tests::future_origin_zero_auth_and_inverted_order_are_refused', 'session_window::tests::expired_policy_extension_and_missing_terminal_reserve_are_refused', 'session_window::tests::scheduler_conversion_refuses_overflow_instead_of_rebasing', 'assembly::controlled_reservation_tests::diagnostic_exact_47_updates_and_one_more_byte_keep_play_and_shutdown_reserved', 'assembly::controlled_reservation_tests::railway_exact_64_updates_and_one_more_byte_refuse_phase_borrowing', 'assembly::controlled_reservation_tests::configuration_groups_round_separately_with_recovery_health_and_finished_tails', 'assembly::controlled_reservation_tests::payload_zero_and_one_over_existing_maximum_are_rejected', 'assembly::controlled_reservation_tests::exact_byte_cap_still_needs_update_credit_and_one_over_fails_byte_credit', 'assembly::controlled_reservation_tests::configuration_total_and_both_checked_additions_reject_incoherent_or_overflowing_bounds', 'assembly::controlled_reservation_tests::railway_play_allowance_cannot_expand_bootstrap_or_diagnostic_credit', 'assembly::controlled_reservation_tests::actual_configuration_metadata_preserves_both_original_plan_profiles_and_deadlines', 'assembly::controlled_reservation_tests::progressed_configuration_and_one_over_finite_work_caps_refuse_before_native_setup', 'assembly::controlled_reservation_tests::initialized_binding_absence_still_refuses_without_an_identity_or_model', 'session_loop::admission_preparation_tests::original_pre_auth_plan_binding_preserves_both_policy_windows_without_admission', 'session_loop::admission_preparation_tests::substituted_auth_whole_or_policy_cannot_rebind_the_pre_auth_plan'], 'flow-optimized': ['survival_session::controlled_connection_tests::resident_borrow_rejects_wrong_identity_and_freeze_without_extracting_owner', 'survival_session::controlled_connection_tests::framed_empty_inventory_earns_both_pickaxes_builds_and_reconnects_same_resident', 'survival_session::controlled_connection_tests::framed_refusal_replay_and_future_state_resync_without_model_mutation', 'survival_session::controlled_connection_tests::framed_eof_retains_table_and_cursor_then_recovery_only_withdraws_before_close', 'survival_session::controlled_connection_tests::framed_early_finish_without_delayed_policy_consumes_one_receipt_and_keeps_next_sequence_usable', 'survival_session::controlled_connection_tests::source_frozen_and_internal_preparation_faults_after_request_publish_nothing', 'survival_session::controlled_connection_tests::internal_delayed_harvest_tick_failure_keeps_pending_attempt_and_clock', 'survival_session::controlled_connection_tests::framed_partial_output_failure_keeps_committed_ground_item_for_reconnect_pickup', 'survival_session::controlled_connection_tests::framed_full_sixteen_entry_pipeline_preserves_one_earned_item_and_refuses_seventeenth', 'survival_session::controlled_connection_tests::framed_controlled_drag_left_right_inputs_offhand_duplicate_and_replayed_end', 'survival_session::controlled_connection_tests::framed_controlled_drag_table_preview_eof_unfinished_intent_and_recovery', 'survival_session::controlled_connection_tests::framed_controlled_drag_refusals_interruption_expiry_prediction_and_close_conserve', 'survival_session::controlled_connection_tests::framed_controlled_drag_partial_output_failure_reconnect_retains_exact_committed_distribution', 'survival_session::controlled_connection_tests::framed_controlled_drag_history_fifteen_sixteen_seventeen_and_failed_end_keep_earned_item', 'survival_session::controlled_connection_tests::framed_controlled_drag_source_variant_preserves_original_default_fixture', 'survival_session::controlled_connection_tests::framed_controlled_drag_five_over_three_keeps_literal_remainder', 'survival_session::controlled_connection_tests::framed_controlled_drag_earned_sixty_eight_planks_clips_without_redistribution'], 'world-optimized': ['named_octave_seed::tests::standard_short_md5_vectors_use_independent_literal_digests', 'named_octave_seed::tests::digest_halves_are_big_endian_with_high_bits_preserved', 'named_octave_seed::tests::bounded_labels_have_exact_ascii_and_bit_length', 'unadjusted_normal_construction::tests::named_child_accounting_includes_the_final_bound_one_word', 'unadjusted_normal_construction::tests::named_child_accounting_includes_an_actual_rejected_shuffle_word', 'every_supported_label_matches_independently_generated_digest_halves', 'adjacent_and_extreme_unsupported_indices_are_refused', 'corresponding_factory_words_are_xored_without_seed_upgrade', 'matching_factory_hash_normalizes_only_the_resulting_zero_child', 'zero_factory_is_raw_and_repeated_named_requests_are_pure', 'empty_plan_consumes_four_parent_words_and_no_other_credit', 'all_omitted_original_slots_still_take_the_two_factories', 'sparse_records_bind_original_slot_tags_and_octave_labels_independently', 'whole_name_budget_precedes_parent_budget_and_child_construction', 'exact_child_and_name_credits_succeed_without_borrowing_other_budgets', 'maximum_surplus_counters_are_debited_independently_without_overflow', 'partial_and_last_child_failures_roll_back_every_caller_field', 'retained_zero_negative_zero_and_underflow_amplitudes_still_construct_pairs', 'late_sampler_failure_preserves_parent_credits_and_prior_sampler', 'first_and_second_factories_and_wrong_shared_parent_are_distinguishable', 'maximum_records_use_sixty_four_named_requests_and_only_four_parent_words', 'every_publicly_constructible_plan_index_is_in_the_frozen_label_domain'], 'native-api-docs': ['crates/ironleaf-playtest-host/src/session_pipeline.rs - session_pipeline::run_controlled_session (line 585) - compile fail', 'crates/ironleaf-playtest-host/src/session_pipeline.rs - session_pipeline::run_controlled_session (line 589) - compile fail', 'crates/ironleaf-playtest-host/src/session_pipeline.rs - session_pipeline::run_controlled_session (line 593) - compile fail', 'crates/ironleaf-playtest-host/src/session_pipeline.rs - session_pipeline::run_controlled_session (line 597) - compile fail', 'crates/ironleaf-playtest-host/src/session_pipeline.rs - session_pipeline::run_controlled_socket (line 681) - compile fail', 'crates/ironleaf-playtest-host/src/session_pipeline.rs - session_pipeline::run_controlled_socket (line 699) - compile fail', 'crates/ironleaf-playtest-host/src/session_pipeline.rs - session_pipeline::run_controlled_socket (line 718) - compile fail', 'crates/ironleaf-playtest-host/src/session_pipeline.rs - session_pipeline::run_controlled_socket (line 736) - compile fail']}
NATIVE_SOCKET_DOC_CASES = [{'source_start_line': 585, 'source_end_line': 588, 'code_bytes': 138, 'code_sha256': '426955b60e0e63c875456b9bfb56bbad9c6288772c30b78422a09934e16a89e1', 'function': 'cannot_clone', 'ordinal': 1, 'kind': 'preserved_old', 'expected_primary_class': ['E0599'], 'actual_diagnostics': 'NOT_RUN'}, {'source_start_line': 589, 'source_end_line': 592, 'code_bytes': 122, 'code_sha256': 'a432fd269762bd7b3785e55ed5cc47f6dae7751a3968b7c97f89362eee880205', 'function': 'cannot_construct', 'ordinal': 2, 'kind': 'preserved_old', 'expected_primary_class': ['E0063', 'E0451'], 'actual_diagnostics': 'NOT_RUN'}, {'source_start_line': 593, 'source_end_line': 596, 'code_bytes': 152, 'code_sha256': 'bf957a802680b6dbf3ba16c40bcc4450ae80127612f789f56487a275be3396af', 'function': 'cannot_extract', 'ordinal': 3, 'kind': 'preserved_old', 'expected_primary_class': ['E0616'], 'actual_diagnostics': 'NOT_RUN'}, {'source_start_line': 597, 'source_end_line': 613, 'code_bytes': 837, 'code_sha256': '5d01d4b0b1286f97d9558e102119780018c7f8f45e3bf2d2747cab9c171ccc66', 'function': 'cannot_escape_local', 'ordinal': 4, 'kind': 'preserved_old', 'expected_primary_class': ['E0515'], 'actual_diagnostics': 'NOT_RUN'}, {'source_start_line': 681, 'source_end_line': 697, 'code_bytes': 770, 'code_sha256': 'c738ef9d544c6e4140b4c5e945cfe403185aa0b762502c3294054e04b6c09942', 'function': 'cannot_escape_local', 'ordinal': 5, 'kind': 'new_entry', 'expected_primary_class': ['E0515'], 'actual_diagnostics': 'NOT_RUN'}, {'source_start_line': 699, 'source_end_line': 716, 'code_bytes': 814, 'code_sha256': '51d6190da1d48b9c31ec1597bc0a61485afdceaad4edff9f770305a3f9538e5c', 'function': 'cannot_escape_local_resident', 'ordinal': 6, 'kind': 'new_entry', 'expected_primary_class': ['E0515'], 'actual_diagnostics': 'NOT_RUN'}, {'source_start_line': 718, 'source_end_line': 734, 'code_bytes': 604, 'code_sha256': '337134c4e95e6e6f0466ad9a26a050574c7c1e6b89d03a8f1a04fcad2c7b9c70', 'function': 'cannot_reset_pending', 'ordinal': 7, 'kind': 'new_entry', 'expected_primary_class': ['E0506'], 'actual_diagnostics': 'NOT_RUN'}, {'source_start_line': 736, 'source_end_line': 755, 'code_bytes': 727, 'code_sha256': '021945677edf886516f2e4d6161cea5b2f9afe7ef8494ce230156b93580bdfbe', 'function': 'cannot_reset_blocked', 'ordinal': 8, 'kind': 'new_entry', 'expected_primary_class': ['E0506'], 'actual_diagnostics': 'NOT_RUN'}]
SOURCE = BASE = None  # Resolve inside guarded entrypoint, so preflight failures emit a result.
ENV = os.environ.copy()  # Retain platform proxy, CA trust and loader routing.
START = time.monotonic()
events, known, ancestry = [], {}, {}
console_bytes, result_emitted, qualification_passed = 0, False, False
phase = "initialization"
allocation_disappearances = 0
supervisor_identity = None


def error_details(error):
    return {"type": type(error).__name__, "filename": getattr(error, "filename", None),
            "phase": phase, "message": str(error)[:1024]}


def emit_result(result, save=False):
    global result_emitted, qualification_passed
    data = json.dumps(result, separators=(",", ":"))
    if len(data.encode()) >= MIB:
        result = {"status": "FAIL", "failure": result.get("failure"),
                  "summary_failure": "result reserve exceeded", "source": COMMIT,
                  "full_result_sha256": hashlib.sha256(data.encode()).hexdigest()}
        data = json.dumps(result)
    if save:
        try:
            with (BASE / "evidence/result.json").open("x") as handle:
                handle.write(data)
        except BaseException as error:
            result["status"] = "FAIL"; result["receipt_write_failure"] = error_details(error)
            data = json.dumps(result)
    if result["status"] != "PASS":
        print("CONTROLLEDSOCKETENTRYFBC446A8_FAILURE " + json.dumps({"failure": result.get("failure"),
              "receipt_write_failure": result.get("receipt_write_failure"),
              "summary_failure": result.get("summary_failure")}, ensure_ascii=True)[:4096], flush=True)
    print("\nCONTROLLEDSOCKETENTRYFBC446A8_FINAL_RESULT " + data, flush=True); result_emitted = True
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


def run(label, argv, seconds, cwd=None):
    global console_bytes, phase, supervisor_identity
    cwd = SOURCE if cwd is None else cwd
    phase = label + ":resource-admission"
    sample(); require(headroom() >= 512*MIB, "512 MiB admission headroom unavailable")
    known.clear(); ancestry.clear(); beginning = time.monotonic(); last_sample = beginning-2
    supervisor_identity = launch_identity(processes())
    record = {"label": label, "argv": argv, "cwd": str(cwd), "logs": {}}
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
            owned_snapshot(processes(), group)
            if now-last_sample >= 2:
                sample(); last_sample = now
            for key, _ in selector.select(.2):
                chunk = os.read(key.fileobj.fileno(), 65536)
                handle, digest, name = key.data
                if not chunk:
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
                selector.close()
                for handle in handles:
                    handle.close()
                    data = Path(handle.name).read_bytes()
                    record["logs"][Path(handle.name).name] = {
                        "bytes": len(data), "sha256": hashlib.sha256(data).hexdigest()}
                record["observed_births"] = known.copy(); record["parent_births"] = ancestry.copy()
            except BaseException as error:
                record["log_finalization_failure"] = error_details(error)
                if pending_error is None:
                    raise
            finally:
                signal.pthread_sigmask(signal.SIG_SETMASK, previous_mask)
    phase = label + ":post-sample"; sample()
    return (BASE / "evidence" / f"{label}.stdout.log").read_text(errors="replace")


def inspect_native_doc_diagnostics(output, expected_names):
    """Require actual per-example compiler errors, not only compile_fail status."""
    require(len(output.encode()) <= 512 * 1024, "native doctest diagnostic output exceeds bound")
    clean = re.sub(r"\x1b\[[0-?]*[ -/]*[@-~]", "", output).replace("\r\n", "\n")
    require(len(expected_names) == 4 and len(set(expected_names)) == 4, "exact four doctest identities required")
    base_names = [name.removesuffix(" - compile fail") for name in expected_names]
    require(all(a != b for a, b in zip(base_names, expected_names)), "doctest mode suffix missing")
    sections = list(re.finditer(r"(?m)^---- (?P<name>[^\n]+) stdout ----[ \t]*$", clean))
    require(len(sections) == 4 and {m.group("name") for m in sections} == set(base_names),
            "four exact rustdoc captured diagnostic sections required")
    primary_pattern = r"(?m)^error(?:\[(E[0-9]{4})\])?:[ \t]*([^\n]*)$"
    require(not re.search(primary_pattern, clean[:sections[0].start()]), "compiler error outside named doctest evidence")
    checks = []
    for index, section in enumerate(sections):
        name = section.group("name")
        ordinal = base_names.index(name)
        end = sections[index + 1].start() if index + 1 < len(sections) else len(clean)
        body = clean[section.end():end]
        errors = re.findall(primary_pattern, body)
        errors = [(code, message) for code, message in errors
                  if not (not code and re.fullmatch(r"aborting due to [1-9][0-9]* previous errors?(?:; [^\n]*)?", message))]
        require(errors, "captured doctest lacks actual primary compiler error: " + name)
        # A different code/message is a failed gate even if rustdoc calls it ok.
        # Thus E0432/E0433/E0463 and missing type/value/import failures cannot pass.
        for code, message in errors:
            if ordinal == 0:
                valid = code == "E0599" and re.search(
                    r"no method named `clone`.*DeclaredAdmission", message)
            elif ordinal == 1:
                valid = ((not code and re.search(
                    r"cannot construct `[^`]*DeclaredAdmission` with struct literal syntax due to private fields", message))
                    or (code == "E0451" and "DeclaredAdmission" in message
                        and "private" in message and re.search(r"`(?:owner|declared)`", message)))
            elif ordinal == 2:
                valid = code == "E0616" and re.search(
                    r"field `owner` of struct `[^`]*DeclaredAdmission` is private", message)
            else:
                valid = ((code == "E0515" and re.search(
                    r"cannot return (?:value|reference) referencing (?:local variable|function parameter|local data) `local`", message))
                    or (code == "E0597" and "`local` does not live long enough" in message))
            require(valid, "unrelated or missing intended compiler diagnostic in " + name + ": " + (code or "uncoded"))
        if ordinal == 3:
            require("run_controlled_session" in body and "local" in body,
                    "lifetime refusal must reference actual local admission call")
        checks.append({"test": name,
                       "intended_class": ["nonclone", "private-construction", "private-owner", "local-owner-lifetime"][ordinal],
                       "actual_primary_codes": [code or "uncoded-private-construction" for code, _ in errors],
                       "diagnostic_sha256": hashlib.sha256(body.encode()).hexdigest()})
    return {"native_api_actual_diagnostic_checks": checks}





def native_socket_doc_source_facts():
    """Bind the eight actual original Rust examples before diagnostic credit."""
    path = SOURCE / "crates/ironleaf-playtest-host/src/session_pipeline.rs"
    before = path.lstat()
    require(stat.S_ISREG(before.st_mode) and before.st_size <= 65536,
            "native API source kind/size rejected")
    with path.open("rb") as stream:
        opened = os.fstat(stream.fileno())
        require((before.st_dev, before.st_ino, before.st_size, before.st_mtime_ns) ==
                (opened.st_dev, opened.st_ino, opened.st_size, opened.st_mtime_ns),
                "native API source identity changed before read")
        raw = stream.read(65537)
    after = path.stat()
    require(len(raw) == before.st_size and len(raw) <= 65536 and
            (before.st_dev, before.st_ino, before.st_size, before.st_mtime_ns) ==
            (after.st_dev, after.st_ino, after.st_size, after.st_mtime_ns),
            "native API source changed during bounded read")
    lines = raw.decode("utf-8").replace("\r\n", "\n").splitlines()
    require(len(NATIVE_SOCKET_DOC_CASES) == 8, "exact eight source cases required")
    facts = []
    for index, case in enumerate(NATIVE_SOCKET_DOC_CASES):
        start, end = case["source_start_line"], case["source_end_line"]
        require(1 <= start < end <= len(lines) and
                lines[start - 1] == "/// " + chr(96) * 3 + "compile_fail" and
                lines[end - 1] == "/// " + chr(96) * 3,
                "native API source fence mismatch")
        selected = lines[start:end - 1]
        require(all(line.startswith("///") for line in selected),
                "native API source comment prefix mismatch")
        code = ("\n".join(line[4:] if line.startswith("/// ") else line[3:]
                          for line in selected) + "\n").encode()
        require(len(code) == case["code_bytes"] and
                hashlib.sha256(code).hexdigest() == case["code_sha256"] and
                ("fn " + case["function"] + "(" in code.decode() or
                 "fn " + case["function"] + "<" in code.decode()),
                "native API exact example bytes changed")
        function = "run_controlled_session" if index < 4 else "run_controlled_socket"
        test = ("crates/ironleaf-playtest-host/src/session_pipeline.rs - "
                "session_pipeline::" + function + " (line " + str(start) + ")")
        facts.append({"test": test, "source_start_line": start,
                      "source_end_line": end, "code_bytes": len(code),
                      "code_sha256": case["code_sha256"],
                      "function": case["function"], "kind": case["kind"]})
    return facts


def inspect_socket_entry_doc_diagnostics(output, expected_names):
    """Preserve the old four-case parser; validate four new exact borrow errors."""
    require(len(output.encode()) <= 512 * 1024,
            "native doctest diagnostic output exceeds bound")
    require(len(expected_names) == 8 and len(set(expected_names)) == 8,
            "exact eight doctest identities required")
    source_facts = native_socket_doc_source_facts()
    clean = re.sub(r"\x1b\[[0-?]*[ -/]*[@-~]", "", output).replace("\r\n", "\n")
    base_names = [name.removesuffix(" - compile fail") for name in expected_names]
    require(all(a != b for a, b in zip(base_names, expected_names)) and
            base_names == [fact["test"] for fact in source_facts],
            "exact source-bound doctest identities required")
    sections = list(re.finditer(r"(?m)^---- (?P<name>[^\n]+) stdout ----[ \t]*$", clean))
    require(len(sections) == 8 and
            {section.group("name") for section in sections} == set(base_names),
            "eight exact rustdoc captured sections required")
    primary = r"(?m)^error(?:\[(E[0-9]{4})\])?:[ \t]*([^\n]*)$"
    require(not re.search(primary, clean[:sections[0].start()]),
            "compiler error outside named doctest evidence")
    chunks = {}
    bodies = {}
    for index, section in enumerate(sections):
        end = sections[index + 1].start() if index + 1 < len(sections) else len(clean)
        name = section.group("name")
        chunks[name] = clean[section.start():end]
        bodies[name] = clean[section.end():end]
    # These are unchanged actual captured sections, not synthetic diagnostics.
    original_projection = clean[:sections[0].start()] + "".join(
        chunks[name] for name in base_names[:4])
    original = inspect_native_doc_diagnostics(original_projection, expected_names[:4])
    checks = list(original["native_api_actual_diagnostic_checks"])
    tick = chr(96)
    for ordinal, name in enumerate(base_names[4:], start=4):
        body = bodies[name]
        errors = [(code, message) for code, message in re.findall(primary, body)
                  if not (not code and re.fullmatch(
                      r"aborting due to [1-9][0-9]* previous errors?(?:; [^\n]*)?", message))]
        require(errors, "new native example lacks actual primary compiler error: " + name)
        for code, message in errors:
            if ordinal in (4, 5):
                valid = code == "E0515" and re.search(
                    r"cannot return (?:value|reference) referencing "
                    r"(?:local variable|function parameter|local data) " +
                    re.escape(tick + "local" + tick), message)
                if code == "E0597":
                    valid = (message == tick + "local" + tick + " does not live long enough" and
                             "run_controlled_socket" in body and
                             re.search(r"&mut\s+local\b", body) and
                             "argument requires that " + tick + "local" + tick +
                             " is borrowed for " + tick + "'static" + tick in body and
                             tick + "local" + tick + " dropped here while still borrowed" in body)
            else:
                valid = (code == "E0506" and
                         "cannot assign to " + tick + "*slot" + tick in message and
                         "borrowed" in message)
            require(valid, "unrelated or missing intended new borrow diagnostic in " +
                    name + ": " + (code or "uncoded"))
        require("run_controlled_socket" in body,
                "new borrow error lacks actual accepted-socket API expression")
        if ordinal in (4, 5):
            require(re.search(r"&mut\s+local\b", body),
                    "new lifetime error lacks original local-owner borrow")
        else:
            require(re.search(r"\*slot\s*=\s*None", body),
                    "new exclusivity error lacks actual slot replacement")
            if ordinal == 6:
                require(re.search(r"pending\s*\.\s*await", body),
                        "pending-slot error lacks later use of actual pending future")
            else:
                require(re.search(r"drop\s*\(\s*connection\s*\)", body),
                        "blocked-slot error lacks actual retained connection use")
        checks.append({"test": name,
                       "intended_class": ["local-slot-lifetime", "local-resident-lifetime",
                                          "pending-slot-exclusivity", "blocked-slot-exclusivity"][ordinal - 4],
                       "actual_primary_codes": [code for code, _ in errors],
                       "diagnostic_sha256": hashlib.sha256(body.encode()).hexdigest(),
                       "source_code_sha256": source_facts[ordinal]["code_sha256"]})
    return {"native_api_actual_diagnostic_checks": checks,
            "native_api_source_case_checks": source_facts}


def inspect_release_branding(binary, source, deadline):
    """Bounded static asset decode and streaming ELF inspection; never execute it."""
    def live():
        require(time.monotonic() < deadline, "release inspection deadline exhausted")
    live()
    asset = source / "crates/ironleaf-playtest-host/assets/ironleaf-status-icon.base64"
    png_path = asset.with_suffix(".png")
    for path, size in ((asset, 8478), (png_path, 6340)):
        mode = path.lstat().st_mode
        require(stat.S_ISREG(mode) and path.stat().st_size == size, "logo source kind/size mismatch")
    literal = asset.read_bytes()
    require(hashlib.sha256(literal).hexdigest() == "3e49ef6052462b458c4976e66ca18f6c64614b99d60bf6aab30e738b7fbc5979", "logo literal mismatch")
    require(literal.startswith(b"data:image/png;base64,"), "logo MIME prefix mismatch")
    png = base64.b64decode(literal[len(b"data:image/png;base64,"):], validate=True)
    require(len(png) == 6340 and png == png_path.read_bytes(), "logo decoded source mismatch")
    png_hash = hashlib.sha256(png).hexdigest()
    require(png_hash == "dfc67bc0701a742554e7201cc4331bb28108b7b829206eaa882671073696109e", "logo PNG identity mismatch")
    require(png[:8] == b"\x89PNG\r\n\x1a\n", "logo PNG signature mismatch")
    position, types, idat = 8, [], bytearray()
    while position < len(png):
        live()
        require(position + 12 <= len(png), "truncated PNG chunk")
        size = int.from_bytes(png[position:position+4], "big")
        kind = png[position+4:position+8]
        end = position + 12 + size
        require(end <= len(png), "PNG chunk size overflow")
        data = png[position+8:position+8+size]
        crc = int.from_bytes(png[position+8+size:end], "big")
        require(zlib.crc32(kind + data) & 0xffffffff == crc, "PNG chunk CRC mismatch")
        types.append(kind)
        if kind == b"IHDR":
            require(len(types) == 1 and size == 13 and
                    struct.unpack(">IIBBBBB", data) == (64, 64, 8, 6, 0, 0, 0), "PNG IHDR mismatch")
        if kind == b"IDAT":
            idat.extend(data)
        if kind == b"IEND":
            require(size == 0 and end == len(png), "PNG IEND/trailing bytes mismatch")
        position = end
    require(types.count(b"IHDR") == 1 and types[-1] == b"IEND" and
            types.count(b"IEND") == 1 and b"IDAT" in types, "PNG required chunks missing")
    # Exact bounded RGBA rows, including all filter reconstruction. No image output.
    decoder = zlib.decompressobj()
    filtered = decoder.decompress(bytes(idat), 64 * (1 + 64 * 4) + 1)
    require(len(filtered) == 64 * 257 and decoder.eof and not decoder.unused_data
            and not decoder.unconsumed_tail, "PNG deflate size/end mismatch")
    previous = bytearray(256)
    for y in range(64):
        live()
        filter_type = filtered[y * 257]
        require(filter_type <= 4, "PNG row filter invalid")
        row = bytearray(filtered[y * 257 + 1:(y + 1) * 257])
        for x in range(256):
            left = row[x - 4] if x >= 4 else 0
            up = previous[x]
            corner = previous[x - 4] if x >= 4 else 0
            if filter_type == 0:
                predictor = 0
            elif filter_type == 1:
                predictor = left
            elif filter_type == 2:
                predictor = up
            elif filter_type == 3:
                predictor = (left + up) // 2
            else:
                estimate = left + up - corner
                a, b, c = abs(estimate - left), abs(estimate - up), abs(estimate - corner)
                predictor = left if a <= b and a <= c else (up if b <= c else corner)
            row[x] = (row[x] + predictor) & 255
        previous = row
    initial = binary.lstat()
    require(stat.S_ISREG(initial.st_mode) and 20 <= initial.st_size <= 512 * MIB,
            "release ELF kind/size outside inspection bound")
    digest, overlap, present, total = hashlib.sha256(), b"", False, 0
    with binary.open("rb") as handle:
        opened = os.fstat(handle.fileno())
        require((opened.st_dev, opened.st_ino, opened.st_size, opened.st_mtime_ns) ==
                (initial.st_dev, initial.st_ino, initial.st_size, initial.st_mtime_ns), "release changed before inspection")
        header = handle.read(20)
        require(header[:6] == b"\x7fELF\x02\x01" and header[18:20] == b"\x3e\x00", "release is not x86_64 ELF")
        handle.seek(0)
        while True:
            live()
            chunk = handle.read(MIB)
            if not chunk:
                break
            total += len(chunk)
            require(total <= initial.st_size, "release grew during inspection")
            digest.update(chunk)
            window = overlap + chunk
            present = present or literal in window
            overlap = window[-(len(literal) - 1):]
        final = os.fstat(handle.fileno())
    require((final.st_dev, final.st_ino, final.st_size, final.st_mtime_ns) ==
            (initial.st_dev, initial.st_ino, initial.st_size, initial.st_mtime_ns)
            and total == initial.st_size, "release changed during inspection")
    require(present, "release ELF does not embed exact full logo literal")
    live()
    return {"marker": "EXACT_RELEASE_ELF_LOGO_PRESENT", "release_inspect_only_sha256": digest.hexdigest(),
            "png_sha256": png_hash, "literal_sha256": hashlib.sha256(literal).hexdigest(),
            "dimensions": [64, 64], "literal_present": True}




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


def main():
    global SOURCE, BASE, phase
    require(sys.platform == "linux", "Linux required")
    require(all(hasattr(os, name) for name in ("waitid", "WNOWAIT", "pidfd_open"))
            and hasattr(signal, "pidfd_send_signal"), "Linux nonreaping wait/pidfd APIs required")
    require(signal.getsignal(signal.SIGCHLD) != signal.SIG_IGN, "child auto-reaping is unsupported")
    descriptor = os.pidfd_open(os.getpid(), 0)
    os.close(descriptor)  # Capability admission only; never signal the supervisor.
    SOURCE = Path(os.environ["SOURCE_DIR"]).resolve(strict=True)
    BASE = Path(os.environ["RUNNER_TEMP"]).resolve(strict=True) / "ironleaf-playable-db7-tail5"
    require(not BASE.exists() and not BASE.is_symlink(), "owned run path already exists; no overwrite/retry")
    BASE.mkdir(mode=0o700); (BASE / "evidence").mkdir(mode=0o700); (BASE / "tmp").mkdir(mode=0o700)
    with (BASE / "owner.json").open("x") as handle:
        json.dump({"pid": os.getpid(), "source": COMMIT, "started": time.time()}, handle)
    require(ctypes.CDLL(None).prctl(36, 1, 0, 0, 0) == 0, "subreaper unavailable")
    prefix = BASE / "openssl"; tool = BASE / "rustup/toolchains/1.99.0-x86_64-unknown-linux-gnu/bin"
    ENV.update(RUSTUP_HOME=str(BASE / "rustup"), CARGO_HOME=str(BASE / "cargo"),
               CARGO_TARGET_DIR=str(BASE / "target"), OPENSSL_DIR=str(prefix), OPENSSL_LIB_DIR=str(prefix / "lib"),
               OPENSSL_INCLUDE_DIR=str(prefix / "include"), IRONLEAF_OPENSSL_359_PREFIX=str(prefix),
               OPENSSL_NO_VENDOR="1", CARGO_BUILD_JOBS="1", RUST_TEST_THREADS="1", CARGO_INCREMENTAL="0",
               CARGO_PROFILE_DEV_DEBUG="0", CARGO_PROFILE_TEST_DEBUG="0", PYTHONDONTWRITEBYTECODE="1",
               RUSTUP_AUTO_INSTALL="0", CONTROLLEDSOCKETENTRYFBC446A8_OWNED=str(BASE), SOURCE_DIR=str(SOURCE),
               TMPDIR=str(BASE / "tmp"), TMP=str(BASE / "tmp"), TEMP=str(BASE / "tmp"))
    ENV["PATH"] = str(tool)+os.pathsep+ENV["PATH"]
    ENV["RUSTFLAGS"] = ENV.get("RUSTFLAGS", "")+f" -C link-arg=-Wl,-rpath,{prefix}/lib -Dwarnings"
    ENV["LD_LIBRARY_PATH"] = str(prefix / "lib")+os.pathsep+ENV.get("LD_LIBRARY_PATH", "")
    events.append({"controlled_env": {key: value for key, value in ENV.items()
                                      if key not in ("PATH", "RUSTFLAGS", "LD_LIBRARY_PATH")
                                      and (key not in os.environ or value != os.environ[key])},
                   "inherited_env_names": sorted(os.environ)})
    phase = "source-bookend-before"
    before = bookend(); status = "FAIL"; failure = None; secondary_failures = []
    try:
        phase = "retained-db7-doc-diagnostics-replay"
        fixture = Path(__file__).with_name("retained-db7-native-api-docs.stdout.log")
        initial = fixture.lstat()
        require(stat.S_ISREG(initial.st_mode) and initial.st_size == 8400,
                "retained exact diagnostic fixture kind/size")
        with fixture.open("rb") as saved:
            opened = os.fstat(saved.fileno()); diagnostic_raw = saved.read(8401)
            finished = os.fstat(saved.fileno())
        require((initial.st_dev, initial.st_ino, initial.st_size, initial.st_mtime_ns) ==
                (opened.st_dev, opened.st_ino, opened.st_size, opened.st_mtime_ns) ==
                (finished.st_dev, finished.st_ino, finished.st_size, finished.st_mtime_ns)
                and len(diagnostic_raw) == 8400 and hashlib.sha256(diagnostic_raw).hexdigest() ==
                "12d769c86e9e3bbe9eea432309a541275cd0ade43d6ac8eadca9f2d9ba708873",
                "retained actual DB7 diagnostic bytes changed")
        replayed = inspect_socket_entry_doc_diagnostics(
            diagnostic_raw.decode("utf-8"), ADDITIONAL_REQUIRED_NAMES["native-api-docs"])
        replayed["retained_DB7_diagnostic_replay"] = {
            "actual_compiler_run": 39725346608, "actual_compiler_job": 119647857727,
            "source": COMMIT, "stdout_bytes": len(diagnostic_raw),
            "stdout_sha256": hashlib.sha256(diagnostic_raw).hexdigest(),
            "new_Rustdoc_execution": False, "original_failed_result_preserved": True}
        events.append(replayed)
        launcher = shutil.which("rustup"); require(launcher, "existing rustup launcher required")
        ENV["CONTROLLEDSOCKETENTRYFBC446A8_RUSTUP_LAUNCHER"] = launcher
        run("bootstrap", ["bash", str(Path(__file__).with_name("bootstrap_socketentryfbc446a8.sh"))], 900, BASE)
        provenance = BASE / "evidence/openssl-runtime.json"
        require(provenance.stat().st_size < 65536, "native receipt too large")
        events.append({"native_provenance": json.loads(provenance.read_text())})
        ENV["CARGO_NET_OFFLINE"] = "true"
        cargo = str(tool / "cargo"); flags = ["--locked", "--offline", "-j1"]
        started = time.monotonic()
        feature_set = "railway-playtest,dev-host,guarded-launch,outer-controller"
        checks = [
            ("clippy-default", ["clippy", "--workspace", "--all-targets", *flags, "--", "-D", "warnings"]),
            ("clippy-native", ["clippy", "--workspace", "--all-targets", "--features", "ironleaf-playtest-host/railway-playtest,ironleaf-playtest-host/dev-host,ironleaf-playtest-host/guarded-launch,ironleaf-playtest-host/outer-controller", *flags, "--", "-D", "warnings"]),
            ("release-railway", ["build", "--release", "--target", "x86_64-unknown-linux-gnu", "-p", "ironleaf-playtest-host", "--features", "railway-playtest", "--bin", "ironleaf-railway-playtest", *flags]),
            ("format", ["fmt", "--all", "--", "--check"]),
            ("wall60", ["test", "-p", "ironleaf-host", "--lib", WALL, *flags, "--", "--ignored", "--exact", "--test-threads=1"]),
        ]
        required_names = {
            "unix-stack-regression": [STACK_REGRESSION],
            "workspace": [STACK_REGRESSION, "gameplay_slice::history_storage_tests::replay_owner_bounds_by_value_layout_and_reserves_fallibly_before_use", "session_custody::tests::injected_replay_allocation_projection_error_retains_resumed_owner_and_writer_fence", "survival_session::controlled_connection_tests::framed_full_sixteen_entry_pipeline_preserves_one_earned_item_and_refuses_seventeenth"],
            "native-session": ["survival_session::saved_stamp_tests::actual_confirmed_then_control_only_dirty_drop_retains_writer_marker", "session_pipeline::tests::first_failure_survives_owner_drop_and_preserves_closed_categories", "session_pipeline::tests::acknowledged_prefix_retains_only_bounded_coalesced_tail"],
            "unix-custody": ["actual_confirmed_load_failures_retain_receipted_data_and_never_fallback", "actual_newer_target_refuses_without_adopting_its_generation", "acquired_recipe_and_real_platform_checkpoint_resume"],
            "flow-optimized": ["survival_session::controlled_connection_tests::" + name for name in (
                "framed_early_finish_without_delayed_policy_consumes_one_receipt_and_keeps_next_sequence_usable",
                "framed_empty_inventory_earns_both_pickaxes_builds_and_reconnects_same_resident",
                "framed_eof_retains_table_and_cursor_then_recovery_only_withdraws_before_close",
                "framed_partial_output_failure_keeps_committed_ground_item_for_reconnect_pickup",
                "framed_refusal_replay_and_future_state_resync_without_model_mutation",
                "internal_delayed_harvest_tick_failure_keeps_pending_attempt_and_clock",
                "resident_borrow_rejects_wrong_identity_and_freeze_without_extracting_owner",
                "source_frozen_and_internal_preparation_faults_after_request_publish_nothing",
                "framed_full_sixteen_entry_pipeline_preserves_one_earned_item_and_refuses_seventeenth")],
            "resume-optimized": ["closed_connection_revokes_old_request_without_resetting_full_inventory_cursor_or_inputs"],
        }
        required_names["workspace"].extend([
            'survival_session::controlled_connection_tests::framed_controlled_drag_left_right_inputs_offhand_duplicate_and_replayed_end',
            'survival_session::controlled_connection_tests::framed_controlled_drag_table_preview_eof_unfinished_intent_and_recovery',
            'survival_session::controlled_connection_tests::framed_controlled_drag_refusals_interruption_expiry_prediction_and_close_conserve',
            'survival_session::controlled_connection_tests::framed_controlled_drag_partial_output_failure_reconnect_retains_exact_committed_distribution',
            'controlled_drag_player_distribution_discard_duplicate_targets_recipe_and_stale_token',
            'controlled_drag_table_recipe_is_preview_only_and_recovery_refuses_insertion',
            'controlled_drag_earned_tools_refuse_full_target_and_keep_typed_wear_and_budgets',
            'literal_geometry_has_distinct_block_and_native_quart_domains',
            'initial_coverage_tracks_all_cells_as_missing_without_a_default',
            'negative_block_coordinates_match_literal_x_z_y_strides',
            'negative_quart_coordinates_match_literal_native_strides',
            'block_vertical_interval_is_half_open',
            'biome_vertical_interval_is_half_open_in_quart_units',
            'neighboring_negative_chunks_do_not_alias_local_cells',
            'complete_signed_world_coordinate_extremes_are_admitted',
            'coordinate_overflow_precedes_budget_checks',
            'cell_budget_precedes_storage_budget_and_neither_is_truncated',
            'larger_caller_budgets_do_not_expand_geometry',
            'missing_and_unknown_block_reads_refuse_instead_of_returning_zero',
            'missing_and_unknown_biome_reads_are_a_separate_domain',
            'coverage_counts_repeated_and_reversed_draft_transitions',
            'failed_coordinate_writes_preserve_prior_cells_and_coverage',
            'exact_complete_replacement_accepts_opaque_words_without_semantic_claims',
            'both_lengths_are_checked_before_cell_values',
            'excess_domain_length_is_refused_without_slicing_it_away',
            'unknown_blocks_refuse_at_first_stored_nonknown_index',
            'missing_biome_domain_is_not_replaced_by_block_values',
            'late_biome_refusal_preserves_both_previously_complete_domains',
            'draft_inputs_are_copied_and_prior_independent_owners_stay_unchanged',
            'incremental_coverage_requires_every_block_and_every_quart_biome',
            'completeness_refusal_never_changes_a_partially_known_draft',
            'complete_negative_chunk_admits_only_a_borrowed_structural_view',
            'seed_flags_and_all_digest_words_must_match_exactly',
            'fixed_target_layout_and_flag_shape_are_checked_on_both_sides',
            'missing_and_unknown_cells_in_either_draft_domain_refuse_without_debit',
            'every_missing_or_unknown_metadata_domain_is_explicitly_refused',
            'empty_bytes_are_not_known_empty_and_lighting_must_carry_bytes',
            'domain_and_total_metadata_limits_are_inclusive_and_charge_literal_bytes',
            'heightmap_requirements_are_nonempty_bounded_unique_ordered_names',
            'heightmaps_require_exact_names_and_exactly_256_columns',
            'heightmap_values_refuse_both_outside_vertical_bounds_at_the_exact_column',
            'witness_binds_position_identity_stage_revision_and_receipt',
            'exactly_eight_dependencies_are_required_on_both_sides',
            'dependency_requirements_bind_order_identity_and_full_stage',
            'supplied_dependencies_must_match_every_declared_binding',
            'last_dependency_refusal_preserves_prior_destination_and_all_credits',
            'work_limit_refuses_without_debit_and_exact_work_budget_is_consumed',
            'neighbor_block_extent_overflow_preserves_prior_slot_and_credits',
            'real_admission_exports_literal_negative_snapshot_and_unchanged_view',
            'every_dense_block_round_trips_without_filling_unknown_or_air',
            'first_dense_word_is_the_default_even_at_both_numeric_extremes',
            'immutable_input_getter_retains_every_original_domain',
            'evidence_retains_full_identity_and_every_expanded_dependency_binding',
            'evidence_contains_exact_snapshot_hex_full_quart_domain_and_heightmaps',
            'evidence_distinguishes_known_empty_from_opaque_bytes_and_escapes_names',
            'retained_evidence_has_no_semantic_native_neighbor_or_parity_upgrade',
            'shared_view_renderer_keeps_exact_shape_and_refuses_bounds_or_invalid_order',
            'snapshot_entry_and_byte_limits_are_inclusive_and_refusal_does_not_debit',
            'view_evidence_and_combined_returned_byte_limits_have_exact_boundaries',
            'logical_staging_counts_four_entry_records_and_all_returned_bytes',
            'exact_export_work_debits_once_and_one_less_refuses_transactionally',
            'a_later_refusal_preserves_the_previous_export_and_all_available_credit',
            'changing_only_an_opaque_nonblock_domain_changes_retained_evidence',
            'dense_axis_distinguishing_blocks_reconstruct_all_cells_and_exceed_receipt_size',
            'emits_one_bounded_original_admitted_cross_language_vector',
        ])
        required_names["native-session"].extend([
            'survival_session::controlled_connection_tests::framed_controlled_drag_left_right_inputs_offhand_duplicate_and_replayed_end',
            'survival_session::controlled_connection_tests::framed_controlled_drag_table_preview_eof_unfinished_intent_and_recovery',
            'survival_session::controlled_connection_tests::framed_controlled_drag_refusals_interruption_expiry_prediction_and_close_conserve',
            'survival_session::controlled_connection_tests::framed_controlled_drag_partial_output_failure_reconnect_retains_exact_committed_distribution',
            'survival_session::session_loop_borrowed_tests::actual_driver_cancel_retains_open_resident_then_quiescence_closes_and_releases',
            'survival_session::session_loop_borrowed_tests::actual_driver_output_failure_returns_same_resident_and_preserves_refusal',
            'survival_session::session_loop_borrowed_tests::actual_quiescence_output_failure_returns_resident_without_a_save_claim',
        ])
        required_names["flow-optimized"].extend([
            'survival_session::controlled_connection_tests::framed_controlled_drag_left_right_inputs_offhand_duplicate_and_replayed_end',
            'survival_session::controlled_connection_tests::framed_controlled_drag_table_preview_eof_unfinished_intent_and_recovery',
            'survival_session::controlled_connection_tests::framed_controlled_drag_refusals_interruption_expiry_prediction_and_close_conserve',
            'survival_session::controlled_connection_tests::framed_controlled_drag_partial_output_failure_reconnect_retains_exact_committed_distribution',
        ])
        required_names["workspace"].extend([
            'survival_session::controlled_connection_tests::framed_controlled_drag_history_fifteen_sixteen_seventeen_and_failed_end_keep_earned_item',
            'empty_plan_has_no_states_and_still_admits_original_coordinates',
            'state_cap_precedes_count_mismatch',
            'retained_count_refuses_missing_and_extra_pairs',
            'omitted_original_slots_require_only_the_retained_source_tags',
            'original_source_tag_is_not_retained_position_or_octave_index',
            'reordered_duplicate_and_foreign_tags_are_refused',
            'full_order_admission_precedes_delegated_weight_cast_failure',
            'delegated_weight_cast_error_keeps_its_original_octave_index',
            'original_unit_factor_and_literal_origin_fixture_are_preserved',
            'explicit_sparse_pair_fixture_matches_unchanged_delegate',
            'first_and_second_fields_are_used_in_written_order',
            'all32_pairs_produce64_layers_with_bounded_getters',
            'signed_zero_and_underflow_records_are_not_dropped',
            'zero_weight_layers_still_report_scaled_coordinate_errors',
            'construction_success_and_refusal_preserve_input_parts_and_prior_sampler',
            'all_omitted_modifiers_need_no_pairs_but_preserve_original_count',
            'g2_01_empty_unadjusted_plan_has_positive_zero_outputs',
            'g2_02_sparse_records_derive_target_from_modified_amplitudes',
            'g2_03_zero_products_are_retained_and_magnitudes_are_positive_zero',
            'g2_04_negative_default_amplitudes_are_not_rewritten_as_magnitudes',
            'g2_05_explicit_units_and_defaults_have_identical_completed_metadata',
            'g2_06_retained_modifier_adjustments_reuse_established_deviation_bits',
            'g2_07_small_positive_magnitudes_preserve_compensated_target',
            'g2_08_magnitude_mapping_precedes_reduction_without_changing_signed_records',
            'g2_09_unit_pipeline_uses_the_independent_target_deviation_and_factor_literals',
            'g2_10_all_zero_modifiers_omit_all_original_slots',
            'g2_11_full_capacity_keeps_the_original_upper_slot_metadata',
            'g2_12_base_range_precedes_all_delegated_errors',
            'g2_13_initial_amplitude_admission_precedes_count_and_modifiers',
            'g2_14_count_cap_precedes_modifier_length',
            'g2_15_modifier_length_precedes_modifier_value',
            'g2_16_invalid_modifier_keeps_its_original_sparse_source_index',
            'g2_17_modified_amplitude_overflow_precedes_later_nan',
            'g2_18_complete_parameter_admission_precedes_deviation_arithmetic',
            'g2_19_nested_deviation_index_is_retained_position_not_original_slot',
            'g2_20_nonfinite_target_diagnostics_do_not_hoist_factor_admission',
            'g2_21_subnormal_underflow_keeps_both_signed_records',
            'g2_22_refusal_preserves_caller_bits_and_every_previous_getter',
            'crates/ironleaf-world/src/unadjusted_normalization.rs - unadjusted_normalization (line 20) - compile fail',
            'crates/ironleaf-world/src/unadjusted_normalization.rs - unadjusted_normalization (line 30) - compile fail',
        ])
        required_names["native-session"].extend([
            'survival_session::controlled_connection_tests::framed_controlled_drag_history_fifteen_sixteen_seventeen_and_failed_end_keep_earned_item',
        ])
        required_names["flow-optimized"].extend([
            'survival_session::controlled_connection_tests::framed_controlled_drag_history_fifteen_sixteen_seventeen_and_failed_end_keep_earned_item',
        ])
        for label, names in ADDITIONAL_REQUIRED_NAMES.items():
            required_names.setdefault(label, []).extend(name for name in names if name not in required_names[label])
        required_names['workspace'].extend(['survival_session::controlled_connection_tests::framed_controlled_hand_swap_two_controls_cursor_counts_and_old_clicks', 'survival_session::controlled_connection_tests::framed_controlled_hand_swap_refuses_drag_correction_close_table_and_recovery', 'survival_session::controlled_connection_tests::controlled_hand_swap_encoding_capacity_failure_preserves_mining_and_every_owner', 'survival_session::controlled_connection_tests::controlled_hand_swap_preparation_faults_do_not_use_legacy_or_mutate_custody', 'survival_session::controlled_connection_tests::framed_controlled_hand_swap_partial_output_failure_reconnect_keeps_exact_hands', 'survival_session::controlled_connection_tests::controlled_hand_swap_success_cancels_mining_without_time_or_prediction_receipts', 'session_custody::resource_hand_tests::resource_yard_tests::resource_cadence_yard_tests::playable_legacy_journey_tests::legacy_worker_first_jump_mine_place_and_paired_epoch_reconnect_preserve_custody'])
        required_names['native-session'].extend(['survival_session::controlled_connection_tests::framed_controlled_hand_swap_two_controls_cursor_counts_and_old_clicks', 'survival_session::controlled_connection_tests::framed_controlled_hand_swap_refuses_drag_correction_close_table_and_recovery', 'survival_session::controlled_connection_tests::controlled_hand_swap_encoding_capacity_failure_preserves_mining_and_every_owner', 'survival_session::controlled_connection_tests::controlled_hand_swap_preparation_faults_do_not_use_legacy_or_mutate_custody', 'survival_session::controlled_connection_tests::framed_controlled_hand_swap_partial_output_failure_reconnect_keeps_exact_hands', 'survival_session::controlled_connection_tests::controlled_hand_swap_success_cancels_mining_without_time_or_prediction_receipts', 'session_custody::resource_hand_tests::resource_yard_tests::resource_cadence_yard_tests::playable_legacy_journey_tests::legacy_worker_first_jump_mine_place_and_paired_epoch_reconnect_preserve_custody'])
        required_names['flow-optimized'].extend(['survival_session::controlled_connection_tests::framed_controlled_hand_swap_two_controls_cursor_counts_and_old_clicks', 'survival_session::controlled_connection_tests::framed_controlled_hand_swap_refuses_drag_correction_close_table_and_recovery', 'survival_session::controlled_connection_tests::controlled_hand_swap_encoding_capacity_failure_preserves_mining_and_every_owner', 'survival_session::controlled_connection_tests::controlled_hand_swap_preparation_faults_do_not_use_legacy_or_mutate_custody', 'survival_session::controlled_connection_tests::framed_controlled_hand_swap_partial_output_failure_reconnect_keeps_exact_hands', 'survival_session::controlled_connection_tests::controlled_hand_swap_success_cancels_mining_without_time_or_prediction_receipts'])
        for label, args in checks:
            remaining = 1320-(time.monotonic()-started)
            require(remaining > 0, "aggregate check deadline exhausted")
            output = run(label, [cargo, *args], min(120 if label == "wall60" else 1200, remaining))
            for name in required_names.get(label, []):
                require(f"test {name} ... ok" in output, "required named test did not execute: " + name)
            for name in ADDITIONAL_REQUIRED_NAMES.get(label, []):
                require(output.count(f"test {name} ... ok") == 1, "new named test must pass exactly once: " + name)
            if label == "world-optimized":
                summaries = [tuple(map(int, row)) for row in re.findall(r"test result: ok\. ([0-9]+) passed; ([0-9]+) failed; ([0-9]+) ignored;", output)]
                require(summaries == [(5, 0, 0), (5, 0, 0), (12, 0, 0)], "optimized world groups must be exactly5/5/12 with no failures/ignores")
            if label == "native-api-docs":
                require("test result: ok. 8 passed; 0 failed; 0 ignored;" in output, "all8 native compile-fail docs must pass")
                events.append(inspect_socket_entry_doc_diagnostics(output, ADDITIONAL_REQUIRED_NAMES[label]))
            if label in ("workspace", "native-session", "unix-custody"):
                require(re.search(r"test result: ok\. [1-9][0-9]* passed; 0 failed;", output), "nonzero test suite missing")
            if label == "native-session":
                require("test result: ok. 199 passed; 0 failed; 0 ignored;" in output, "exact integrated native-session test count missing")
            if label in ("flow-optimized", "motion-optimized", "resume-optimized"):
                count = {"flow-optimized": 23, "motion-optimized": 3, "resume-optimized": 1}[label]
                require(f"test result: ok. {count} passed; 0 failed; 0 ignored;" in output, "exact focused test result missing")
            if label == "unix-stack-regression":
                require("test result: ok. 1 passed; 0 failed; 0 ignored;" in output, "original unchanged Unix regression did not execute exactly once")
            if label == "wall60":
                require(f"test {WALL} ... ok" in output and
                        re.search(r"test result: ok\. 1 passed; 0 failed; 0 ignored;", output), "wall60 did not pass exactly one named test")
            if label == "native-provider":
                require(re.search(r"test result: ok\. [1-9][0-9]* passed; 0 failed;", output) and
                        "qualified_native_worker_pairs_and_retained_cfb8_fixture ... ok" in output,
                        "native gate did not execute the original native fixture")
        binary = BASE / "target/x86_64-unknown-linux-gnu/release/ironleaf-railway-playtest"
        phase = "release-elf-branding-inspection"
        events.append(inspect_release_branding(binary, SOURCE, min(started + 1320, time.monotonic() + 30)))
        status = "PASS"
    except BaseException as error:
        failure = error_details(error)
        raise
    finally:
        try:
            phase = "source-bookend-after"
            require(bookend() == before, "source bookend changed"); sample()
        except BaseException as error:
            status = "FAIL"
            if failure is None:
                failure = error_details(error)
            else:
                secondary_failures.append(error_details(error))
        finally:
            emit_result({"status": status, "failure": failure, "source": COMMIT, "tree": TREE,
                         "secondary_failures": secondary_failures,
                         "source_blobs": before, "events": events, "console_raw_bytes": console_bytes,
                         "scope": "Exact unchanged db7 remaining5 Linux gates plus corrected replay of saved actual8 diagnostics; prior10PASS and original FAIL preserved; no client/deployment/parity acceptance",
                         "limits": "sampled observations; GitHub whole-job VM teardown is final isolation"}, save=True)


if __name__ == "__main__":
    signal.signal(signal.SIGTERM, lambda *_: (_ for _ in ()).throw(RuntimeError("job termination")))
    token = os.urandom(24).hex()
    print(f"::stop-commands::{token}", flush=True)
    try:
        main()
        if not qualification_passed:
            sys.exit(1)
    except BaseException as error:
        if not result_emitted:
            try:
                emit_result({"status": "FAIL", "failure": error_details(error), "source": COMMIT,
                             "tree": TREE, "events": events, "console_raw_bytes": console_bytes})
            except RuntimeError:
                pass
        sys.exit(1)
    finally:
        print(f"\n::{token}::", flush=True)
