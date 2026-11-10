"""Bounded exact test discovery followed by exact execution within owned group."""
import json, os, re, subprocess, sys
from pathlib import Path
# The launcher verifies the complete bundle before this isolated child starts.
# Isolated Python does not add the script directory to sys.path.
sys.path.insert(0, str(Path(os.path.abspath(__file__)).parent))
from log_acceptance import HEADER
BEGIN=b'IRONLEAF_FOCUSED_BEGIN_V1\n'; END=b'IRONLEAF_FOCUSED_END_V1\n'

ENTRY_PROFILE = "entry-default-v1"
NATIVE_STORAGE_PROFILE = "native-storage-v1"
HOST_STORAGE_PROFILE = "host-storage-v1"
HOST_STORAGE_CASES = ('diagnostic_connection::configuration_only_core_tests::core_storage_refuses_zero_budget_before_input_fill', 'diagnostic_connection::configuration_only_core_tests::core_storage_accounts_both_reserved_owners', 'diagnostic_connection::configuration_only_core_tests::freeze_retains_exact_core_after_held_or_expired_without_io', 'diagnostic_connection::shared_actual_transfer_tests::actual_partial_then_unknown_output_retains_offset_fence_and_model')
NATIVE_STORAGE_CASES = ('session_pipeline::native_output_custody::tests::terminal_take_retains_unknown_and_checks_exact_generation', 'session_pipeline::native_output_custody::tests::pending_and_mismatched_offer_do_not_advance', 'session_pipeline::native_output_custody::tests::borrow_conflict_is_sticky_and_preserves_terminal_unknown', 'session_pipeline::native_output_custody::tests::ambiguous_outcomes_cannot_be_replayed_or_restaged', 'session_pipeline::connection_generation_tests::generation_never_wraps_or_reuses_after_exhaustion', 'session_pipeline::connection_generation_tests::seal_identity_check_refuses_wrong_identity_or_zero_generation', 'session_pipeline::connection_generation_tests::concurrent_allocations_are_distinct', 'session_pipeline::tests::dropping_borrowed_partial_ack_future_retains_transfer_owner', 'session_pipeline::tests::ack_transfer_retains_fragmented_ack_and_coalesced_tail', 'session_pipeline::tests::controlled_expected_plan_remains_unavailable', 'session_pipeline::tests::guarded_handoff_selects_guard_and_retains_ack_tail', 'session_pipeline::tests::legacy_handoff_is_explicit_and_retains_input', 'session_pipeline::tests::first_failure_survives_owner_drop_and_preserves_closed_categories', 'session_pipeline::tests::acknowledged_prefix_retains_only_bounded_coalesced_tail', 'shared_alpha_worker::recovery_phase_tests::only_refused_or_checked_rollback_phases_permit_recovery', 'session_pipeline::connection_generation_tests::prepared_storage_is_bounded_and_returns_occupied_value', 'session_pipeline::connection_generation_tests::prepared_slot_refuses_unreserved_and_taken_storage', 'session_loop::admission_preparation_tests::prepared_reservation_failure_retains_exact_unsplit_input', 'assembly::controlled_reservation_tests::initialized_binding_absence_still_refuses_without_an_identity_or_model', 'controlled_resident_loop::retirement_identity_tests::vacant_config_slot_retains_duplicate_receivers_and_never_cancels', 'session_pipeline::tests::config_ack_missing_storage_refuses_before_accessing_empty_phase', 'session_pipeline::shared_config_terminal::storage_tests::shared_reservations_are_empty_and_within_combined_budget', 'session_pipeline::shared_config_terminal::storage_tests::shared_phase_publication_and_restore_reuse_capacity', 'session_loop::admission_preparation_tests::admission_stage_reservations_are_bounded_and_vacant', 'session_loop::admission_preparation_tests::shared_storage_reservation_refusal_keeps_unsplit_tuple', 'session_pipeline::tests::guarded_plan_storage_refuses_missing_and_occupied_without_legacy_fallback', 'shared_frontend::tests::fatal_containment_primitive_retains_marker', 'shared_frontend::tests::fatal_containment_panic_retains_marker', 'shared_frontend::tests::play_cutoff_reserves_terminal_time_and_obeys_ready_limit', 'shared_frontend::tests::alpha_play_loop_uses_policy_budget_and_never_treats_exhaustion_as_success', 'shared_frontend::tests::qualified_shared_context_remains_refused', 'shared_frontend::tests::qualified_shared_startup_remains_refused_before_resources', 'session_loop::admission_preparation_tests::controlled_native_type_combined_prehello_reservations_fit_64k', 'session_loop::admission_preparation_tests::shared_native_type_combined_prehello_reservations_fit_512k', 'session_loop::admission_preparation_tests::development_stop_in_configuration_closes_without_io_and_preserves_prior_refusal', 'launch::shared_selection_tests::alpha30_requires_explicit_shared_resume_and_preserves_fixed_caps', 'shared_frontend::tests::original_deadlines_preserve_selected_window_and_reject_overflow', 'session_loop::admission_preparation_tests::original_pre_auth_plan_binding_preserves_both_policy_windows_without_admission', 'shared_frontend::tests::stable_context_reservation_preserves_missing_and_occupied_inputs', 'session_loop::admission_preparation_tests::structural_context_pair_retains_source_on_occupied_or_missing_plan', 'session_pipeline::shared_config_terminal::storage_tests::retained_context_identity_rejects_absent_or_distinct_owner', 'shared_alpha_owner::shared_model_api::declaration_projection_tests::declaration_requires_all_items_and_exact_present_menu', 'guarded_startup::tests::profile_bound_arm_rejects_cross_profile_and_extra_fields', 'guarded_startup::tests::control_lines_are_exact_and_nonce_is_attempt_local', 'guarded_startup::tests::bounded_parsers_refuse_weak_or_unlimited_observations', 'profile_tests::shared_profile_requires_resume_and_builds_exact_worker_selection', 'lifecycle_profile_tests::selection_and_deadlines_are_bounded_without_extra_terminal_reserve', 'shared_frontend::tests::startup_epoch_selection_refuses_fresh_root_profile_and_epoch_mismatch')

def verify_list(data, exe, case):
    if len(data)>1024*1024 or not data.endswith(b'\n') or b'\r' in data: raise ValueError('invalid list size or framing')
    lines=data.splitlines(); headers=[HEADER.fullmatch(s) for s in lines if s.lstrip().startswith(b'Running ')]
    if len(headers)!=1 or not headers[0] or headers[0].group('exe').decode()!=exe: raise ValueError('wrong or ambiguous list executable')
    names=[s for s in lines if s.endswith(b': test') or s.endswith(b': benchmark')]
    if names != [(case+': test').encode()]: raise ValueError('missing or extra listed case')
    if sum(1 for s in lines if s==b'1 test, 0 benchmarks') != 1: raise ValueError('invalid list count')



# Structured Cargo records are interpreted, never printed. Only fixed error/lint
# codes and exact pinned source paths with bounded numeric spans may escape.
KNOWN_LINTS = frozenset({'dead_code', 'unused_imports', 'unused_variables',
                         'unused_mut', 'unused_must_use', 'unreachable_code',
                         'warnings', 'clippy::expect_used', 'clippy::unwrap_used',
                         'clippy::result_large_err', 'clippy::too_many_arguments'})
CARGO_REASONS = frozenset({'compiler-message', 'compiler-artifact', 'build-script-executed', 'build-finished'})


def cargo_json(line):
    def unique(pairs):
        result = {}
        for key, value in pairs:
            if key in result: raise ValueError('duplicate key')
            result[key] = value
        return result
    try:
        value = json.loads(line, object_pairs_hook=unique)
        return value if isinstance(value, dict) else None
    except (ValueError, UnicodeError, RecursionError):
        return None


def discovery_text(raw):
    lines = []
    for line in raw.splitlines(keepends=True):
        if line.startswith(b'{'):
            obj = cargo_json(line)
            if not obj or obj.get('reason') not in CARGO_REASONS: raise ValueError('invalid Cargo envelope')
            reason = obj['reason']
            if reason == 'compiler-message':
                msg = obj.get('message')
                if not (isinstance(obj.get('package_id'), str) and isinstance(obj.get('target'), dict) and
                        isinstance(msg, dict) and isinstance(msg.get('message'), str) and
                        isinstance(msg.get('spans'), list) and 'code' in msg and
                        msg.get('level') in ('warning', 'note', 'help', 'failure-note')):
                    raise ValueError('invalid compiler diagnostic')
            elif reason == 'build-finished':
                if obj.get('success') is not True: raise ValueError('failed Cargo build')
            elif reason == 'compiler-artifact':
                if not (isinstance(obj.get('package_id'), str) and isinstance(obj.get('target'), dict) and
                        isinstance(obj.get('filenames'), list) and type(obj.get('fresh')) is bool):
                    raise ValueError('invalid Cargo artifact')
            elif not (isinstance(obj.get('package_id'), str) and isinstance(obj.get('out_dir'), str)):
                raise ValueError('invalid Cargo build script')
            continue
        lines.append(line)
    return b''.join(lines)


def structured_diagnostics(data, paths):
    records = []
    invalid = False
    for line in data[:1024*1024].splitlines():
        if not line.startswith(b'{'): continue
        obj = cargo_json(line)
        if not obj or obj.get('reason') not in CARGO_REASONS:
            invalid = True
            continue
        if obj.get('reason') != 'compiler-message': continue
        msg = obj.get('message')
        if not isinstance(msg, dict):
            invalid = True
            continue
        if msg.get('level') != 'error': continue
        code_obj = msg.get('code')
        code = code_obj.get('code') if isinstance(code_obj, dict) else None
        if not isinstance(code, str) or not (re.fullmatch(r'E[0-9]{4}', code) or code in KNOWN_LINTS):
            code = 'unknown'
        location = None
        spans = msg.get('spans')
        if isinstance(spans, list):
            for span in spans:
                if not isinstance(span, dict) or span.get('is_primary') is not True: continue
                path = span.get('file_name'); row = span.get('line_start'); col = span.get('column_start')
                if (isinstance(path, str) and path.isascii() and path.encode('ascii') in paths and
                    type(row) is int and type(col) is int and 0 < row < 10000000 and 0 < col < 10000000):
                    location = (path, row, col)
                    break
        if len(records) < 32: records.append((code, location))
    return records, invalid


def uncoded_category(line):
    # Fixed prefixes classify, never reproduce a message or its arguments.
    prefixes = ((b"error: cannot find macro ", b"missing_macro"),
                (b"error: cannot find attribute ", b"missing_attribute"),
                (b"error: cannot find derive macro ", b"missing_derive_macro"),
                (b"error: cannot find type ", b"missing_type"),
                (b"error: cannot find function ", b"missing_function"),
                (b"error: cannot find value ", b"missing_value"),
                (b"error: cannot find module ", b"missing_module"),
                (b"error: unexpected closing delimiter", b"syntax_unexpected_close"),
                (b"error: this file contains an unclosed delimiter", b"syntax_unclosed_delimiter"),
                (b"error: format argument must be a string literal", b"format_nonliteral"),
                (b"error: could not compile ", b"cargo_compile_summary"),
                (b"error: aborting due to ", b"rustc_abort_summary"),
                (b"error: cannot find ", b"unresolved_name"),
                (b"error: expected ", b"syntax_expected"),
                (b"error: mismatched closing delimiter", b"syntax_delimiter"),
                (b"error: unused ", b"unused_denied"),
                (b"error: linking with ", b"link_failure"),
                (b"error: couldn't read ", b"source_read_failure"),
                (b"error: lifetime may not live long enough", b"lifetime"),
                (b"error: implementation of ", b"implementation"),
                (b"error: future cannot be sent between threads safely", b"future_not_send"),
                (b"error: captured variable cannot escape ", b"escaping_capture"),
                (b"error: could not find ", b"unresolved_name"),
                (b"error: macro expansion ignores token", b"macro_expansion"),
                (b"error: no rules expected ", b"macro_rules"),
                (b"error: proc macro panicked", b"proc_macro_panic"),
                (b"error: unknown start of token", b"syntax_token"),
                (b"error: this file contains an unclosed delimiter", b"syntax_delimiter"),
                (b"error: unexpected closing delimiter", b"syntax_delimiter"),
                (b"error: invalid format string", b"format_string"),
                (b"error: format argument must be a string literal", b"format_string"),
                (b"error: environment variable ", b"environment_variable"))
    for prefix, category in prefixes:
        if line.startswith(prefix): return category
    return b"unknown"


def failure_diagnostics(data, reason, status=None):
    # Cargo stderr is merged with stdout. Expose only E-codes and locations
    # exactly present in the pinned inventory, never arbitrary child text.
    inventory = json.loads(Path(__file__).with_name('source_inventory.json').read_text())
    paths = {e['path'].encode('ascii') for e in inventory['entries']
             if re.fullmatch(r'(?:crates|scratch)/[A-Za-z0-9_./-]+\.rs', e['path'])}
    records = []
    pending = None
    plain = 0
    for line in data[:1024*1024].splitlines():
        error = re.match(rb'^error(?:\[(E[0-9]{4})\])?:', line)
        if error:
            plain += 1
            if pending is not None and len(records) < 32:
                records.append((pending, None))
            pending = (b"rustc_error_code", error.group(1)) if error.group(1) else (b"uncoded_category", uncoded_category(line))
            continue
        if pending is not None:
            loc = re.fullmatch(rb'\s*--> ((?:crates|scratch)/[A-Za-z0-9_./-]+\.rs):([1-9][0-9]{0,6}):([1-9][0-9]{0,6})\s*', line)
            if loc and loc.group(1) in paths:
                if len(records) < 32:
                    records.append((pending, loc.groups()))
                pending = None
    if pending is not None and len(records) < 32:
        records.append((pending, None))
    out = sys.stderr.buffer
    status_text = 'unknown' if status is None else str(status)
    signal = -status if status is not None and status < 0 else None
    signal_text = str(signal) if signal is not None else "none" if status is not None else "unknown"
    truncated = "yes" if reason == "overflow" else "no" if status is not None else "unknown"
    out.write(("IRONLEAF_FOCUSED_DISCOVERY_FAILURE class=" + reason +
               " status=" + status_text + " signal=" + signal_text +
               " truncated=" + truncated + " timeout=unknown error_lines=" + str(plain) + "\n").encode("ascii"))
    structured, invalid = structured_diagnostics(data, paths)
    if invalid or not structured:
        out.write(b"structured_diagnostic=unknown\n")
    for code, location in structured:
        out.write(b"structured_code=" + code.encode('ascii'))
        if location is not None:
            out.write((" location=%s:%d:%d" % location).encode('ascii'))
        out.write(b"\n")
    for (label, value), location in records:
        out.write(label + b"=" + value)
        if location is not None:
            out.write(b" location=" + b":".join(location))
        out.write(b"\n")
    out.flush()


def list_failure_kind(error):
    return "selector" if str(error) in ("missing or extra listed case", "invalid list count") else "protocol"


def discover(cmd, limit=1024*1024):
    # A pipe makes the cap active even for unlinked or anonymous files.  On
    # overflow, close the reader and return without reaping: the outer owned
    # supervisor keeps its session-leader identity and stops all descendants.
    try:
        discovery_cmd = list(cmd)
        discovery_cmd.insert(2, '--message-format=json')
        child=subprocess.Popen([*discovery_cmd, '--list'], stdin=subprocess.DEVNULL,
                               stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
                               close_fds=True, bufsize=0)
    except OSError:
        failure_diagnostics(b"", "spawn")
        return None
    chunks=[]; total=0
    try:
        while True:
            chunk=child.stdout.read(min(65536, limit+1-total))
            if not chunk: break
            total += len(chunk)
            if total > limit:
                chunks.append(chunk[:limit - (total - len(chunk))])
                failure_diagnostics(b"".join(chunks), "overflow")
                return None
            chunks.append(chunk)
    finally:
        child.stdout.close()
    raw = b''.join(chunks)
    status = child.wait()
    if status != 0:
        failure_diagnostics(raw, "signal" if status < 0 else "exit", status)
        return None
    return raw

def validate_selection(rows, profile=ENTRY_PROFILE):
    if profile == NATIVE_STORAGE_PROFILE:
        if type(rows) is not list or len(rows) != 48:
            raise ValueError('invalid native storage selection')
        for index, (row, name) in enumerate(zip(rows, NATIVE_STORAGE_CASES)):
            expected = {'package': 'ironleaf-playtest-host',
                        'target': ['--lib', '--features', 'native-http'],
                        'exe': 'ironleaf_playtest_host', 'case': name,
                        'manifest': 'Cargo.toml'}
            if index == 41:
                expected = {'package': 'ironleaf-integration', 'target': ['--lib'],
                            'exe': 'ironleaf_integration', 'case': name,
                            'manifest': 'Cargo.toml'}
            elif 42 <= index <= 44:
                expected['target'] = ['--lib', '--features', 'guarded-launch']
            elif index == 45:
                expected['target'] = ['--bin', 'ironleaf-playtest-supervisor']
                expected['exe'] = 'ironleaf_playtest_supervisor'
            elif index == 46:
                expected['target'] = ['--bin', 'ironleaf-playtest-controller', '--features', 'outer-controller']
                expected['exe'] = 'ironleaf_playtest_controller'
            if row != expected:
                raise ValueError('native group exact row/package/feature binding')
        return
    if profile == HOST_STORAGE_PROFILE:
        if type(rows) is not list or len(rows) != 4:
            raise ValueError('invalid host storage selection')
        for row, name in zip(rows, HOST_STORAGE_CASES):
            if row != {'package': 'ironleaf-host', 'target': ['--lib', '--features', 'shared-play'], 'exe': 'ironleaf_host', 'case': name, 'manifest': 'Cargo.toml'}:
                raise ValueError('host storage name/order/package/feature binding')
        return
    if profile != ENTRY_PROFILE:
        raise ValueError('unknown focused profile')
    if len(rows) != 13 or len({(r['exe'], r['case']) for r in rows}) != 13:
        raise ValueError('invalid selection')
    counts = [0, 0]
    for r in rows:
        if r['exe'] != r['package'].replace('-', '_'):
            raise ValueError('executable binding')
        if r['package'] == 'ironleaf-host' and r['manifest'] == 'Cargo.toml' and r['target'] == ['--lib', '--features', 'shared-play']:
            counts[0] += 1
        elif r['package'] == 'ironleaf-playtest-host' and r['manifest'] == 'Cargo.toml' and r['target'] == ['--lib']:
            counts[1] += 1
        else:
            raise ValueError('package manifest feature binding')
    if counts != [12, 1]:
        raise ValueError('selection matrix')


def load_selection(profile=ENTRY_PROFILE):
    if profile == ENTRY_PROFILE:
        return json.loads(Path(__file__).with_name('focused_cases.json').read_text())
    if profile not in (NATIVE_STORAGE_PROFILE, HOST_STORAGE_PROFILE):
        raise ValueError('unknown focused profile')
    def unique(pairs):
        value = {}
        for key, item in pairs:
            if key in value:
                raise ValueError('duplicate profile key')
            value[key] = item
        return value
    filename = 'focused_storage_cases.json' if profile == NATIVE_STORAGE_PROFILE else 'focused_host_storage_cases.json'
    data = json.loads(Path(__file__).with_name(filename).read_text(),
                      object_pairs_hook=unique)
    inventory = json.loads(Path(__file__).with_name('source_inventory.json').read_text())
    if (type(data) is not dict or set(data) != {'profile', 'source', 'tree', 'cases'} or
            data['profile'] != profile or
            data['source'] != inventory['source'] or data['tree'] != inventory['tree']):
        raise ValueError('native storage source/tree/profile binding')
    validate_selection(data['cases'], profile)
    return data


def main():
    if len(sys.argv) == 2:
        profile = ENTRY_PROFILE
    elif len(sys.argv) == 3 and sys.argv[2] in (NATIVE_STORAGE_PROFILE, HOST_STORAGE_PROFILE):
        profile = sys.argv[2]
    else:
        return 64
    data=load_selection(profile)
    rows=data['cases']; out=sys.stdout.buffer
    validate_selection(rows, profile)
    out.write(BEGIN);out.flush()
    for i,r in enumerate(rows):
        cmd=[sys.argv[1],'test','--manifest-path',str(Path(os.environ['SOURCE_DIR'])/r['manifest']),'-p',r['package'],*r['target'],'--locked','--offline','-j1',r['case'],'--','--exact']
        raw=discover(cmd)
        if raw is None:return 1
        try:
            raw = discovery_text(raw)
            verify_list(raw,r['exe'],r['case'])
        except ValueError as error:
            failure_diagnostics(raw, list_failure_kind(error), 0)
            return 1
        out.write(f'IRONLEAF_FOCUSED_LIST {i}\n'.encode());out.write(raw);out.write(f'IRONLEAF_FOCUSED_TEST {i}\n'.encode());out.flush()
        p=subprocess.Popen([*cmd,'--test-threads=1'],stdin=subprocess.DEVNULL,stdout=out,stderr=subprocess.STDOUT,close_fds=True)
        rc=p.wait()
        if rc:return rc if rc>0 else 128-rc
        out.write(f'IRONLEAF_FOCUSED_DONE {i}\n'.encode());out.flush()
    out.write(END);out.flush();return 0
if __name__=='__main__':sys.exit(main())
