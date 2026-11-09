"""Bounded line-based settlement evidence; invalid/incomplete streams are unknown."""
import hashlib
import json

PHASE = "IRONLEAF_STORAGE_PHASE_V1 "
FINAL = "IRONLEAF_STORAGE_FINAL_V1 "
MAX_PHASES = 32
MAX_LINE_BYTES = 4096
EXPECTED_PHASES = ('supervision-models', 'bootstrap', 'integration-default-check', 'integration-renderer-check', 'host-default-check', 'host-shared-check', 'affected-tests', 'affected-clippy', 'affected-format', 'auth-clippy', 'auth-format', 'full-workspace-tests', 'full-workspace-doctests', 'full-renderer-tests', 'full-workspace-clippy', 'full-workspace-format', 'full-workspace-release-build', 'native-build', 'native-install', 'native-typecheck')
EXPECTED_SOURCE = "872ea9d850a25fddd9195c31bd94c7e17f197349"
EXPECTED_SOURCE_COUNT = 1514
EXPECTED_TREE = "9328396e335fbf52a472963d58b5ce9c8c37d5fa"
NATIVE_PHASES = ('native-control-models', 'bootstrap', 'native-build', 'native-install', 'native-component-tests', 'native-fixed-fixture', 'native-fixed-workload', 'entry-native-release-build', 'strict-native-feature-clippy')
NATIVE_SECONDS = (60, 180, 840, 60, 180, 90, 150, 300, 300)


def unique_pairs(pairs):
    value = {}
    for key, item in pairs:
        if key in value:
            raise ValueError("duplicate field")
        value[key] = item
    return value


def canonical(value):
    return json.dumps(value, sort_keys=True, separators=(",", ":"), ensure_ascii=True)


def inventory_digest(blobs):
    if blobs is None:
        return None
    return hashlib.sha256(canonical(blobs).encode("ascii")).hexdigest()


def phase_records(events):
    rows = []
    for event in events:
        if "label" not in event:
            continue
        error = event.get("primary_failure") or {}
        stop_error = event.get("stop_failure") or {}
        output_error = event.get("log_finalization_failure") or {}
        rows.append({"index": len(rows), "label": str(event["label"])[:80],
                     "exit": event.get("exit"), "stop_confirmed": event.get("stop_confirmed"),
                     "reader_eof": event.get("reader_eof"),
                     "readers_closed": event.get("readers_closed"),
                     "outputs_closed": event.get("outputs_closed"),
                     "failure_type": str(error.get("type", ""))[:80],
                     "stop_failure_type": str(stop_error.get("type", ""))[:80],
                     "output_failure_type": str(output_error.get("type", ""))[:80]})
    if len(rows) > MAX_PHASES:
        raise ValueError("phase count exceeds receipt limit")
    return rows


def encode_settlement(result, receipt_sha256, receipt_saved):
    rows = phase_records(result.get("events", []))
    secondary = result.get("secondary_failures", [])
    if len(secondary) > 8:
        raise ValueError("secondary failure count exceeds receipt limit")
    encoded = [canonical(row) for row in rows]
    phase_hash = hashlib.sha256("".join(value + "\n" for value in encoded).encode("ascii")).hexdigest()
    failure = result.get("failure") or {}
    final = {"schema": "ironleaf-storage-settlement-v1", "status": result.get("status", "FAIL"),
             "source": result.get("source"), "tree": result.get("tree"),
             "source_before_sha256": result.get("source_before_sha256"),
             "source_after_sha256": result.get("source_after_sha256"),
             "source_before_count": result.get("source_before_count"),
             "source_after_count": result.get("source_after_count"),
             "source_bookend_passed": result.get("source_bookend_passed"),
             "phase_count": len(rows), "phases_sha256": phase_hash,
             "failure_type": str(failure.get("type", ""))[:80],
             "failure_phase": str(failure.get("phase", ""))[:120],
             "failure_message": str(failure.get("message", ""))[:240],
             "secondary_failure_types": [str(item.get("type", ""))[:80] for item in secondary],
             "finalization_failure": str((result.get("receipt_write_failure") or {}).get("type", result.get("summary_failure", "")))[:80],
             "receipt_sha256": receipt_sha256, "receipt_saved": receipt_saved}
    lines = [PHASE + value for value in encoded] + [FINAL + canonical(final)]
    if any(len(line.encode("ascii")) > MAX_LINE_BYTES for line in lines):
        raise ValueError("settlement line exceeds bound")
    return lines


def parse_settlement(lines, expected_phases=EXPECTED_PHASES):
    """Return validated settlement or UNKNOWN; unrelated GitHub log lines are ignored."""
    rows, final = [], None
    try:
        for line in lines:
            has_phase, has_final = PHASE in line, FINAL in line
            if not has_phase and not has_final:
                continue
            if has_phase == has_final or len(line.encode("utf8")) > 8192:
                raise ValueError("ambiguous or oversized line")
            if has_phase:
                if final is not None:
                    raise ValueError("phase after final")
                row = json.loads(line.split(PHASE, 1)[1], object_pairs_hook=unique_pairs)
                if (type(row) is not dict or set(row) != {"index", "label", "exit", "stop_confirmed", "reader_eof", "readers_closed", "outputs_closed", "failure_type", "stop_failure_type", "output_failure_type"}
                        or type(row["index"]) is not int or row["index"] != len(rows)
                        or type(row["label"]) is not str or len(row["label"]) > 80
                        or (row["exit"] is not None and type(row["exit"]) is not int)
                        or (row["stop_confirmed"] is not None and type(row["stop_confirmed"]) is not bool)
                        or type(row["reader_eof"]) is not dict or set(row["reader_eof"]) != {"stdout", "stderr"}
                        or any(type(value) is not bool for value in row["reader_eof"].values())
                        or type(row["readers_closed"]) is not bool or type(row["outputs_closed"]) is not bool
                        or any(type(row[k]) is not str or len(row[k]) > 80 for k in ("failure_type", "stop_failure_type", "output_failure_type"))):
                    raise ValueError("invalid or out-of-order phase")
                rows.append(row)
                if len(rows) > MAX_PHASES or tuple(r["label"] for r in rows) != expected_phases[:len(rows)]:
                    raise ValueError("too many phases")
            else:
                if final is not None:
                    raise ValueError("duplicate final")
                final = json.loads(line.split(FINAL, 1)[1], object_pairs_hook=unique_pairs)
        fields = {"schema", "status", "source", "tree", "source_before_sha256", "source_after_sha256", "source_before_count", "source_after_count", "source_bookend_passed", "phase_count", "phases_sha256", "failure_type", "failure_phase", "failure_message", "secondary_failure_types", "finalization_failure", "receipt_sha256", "receipt_saved"}
        if type(final) is not dict or set(final) != fields or final.get("schema") != "ironleaf-storage-settlement-v1":
            raise ValueError("missing final")
        if final["source"] != EXPECTED_SOURCE or final["tree"] != EXPECTED_TREE:
            raise ValueError("wrong source identity")
        if type(final.get("phase_count")) is not int or final["phase_count"] != len(rows):
            raise ValueError("missing phase")
        value = "".join(canonical(row) + "\n" for row in rows).encode("ascii")
        if hashlib.sha256(value).hexdigest() != final.get("phases_sha256"):
            raise ValueError("phase digest mismatch")
        if final.get("status") not in ("PASS", "FAIL"):
            raise ValueError("unknown status")
        for field in ("source_before_sha256", "source_after_sha256", "receipt_sha256"):
            value = final[field]
            if value is not None and (type(value) is not str or len(value) != 64 or any(c not in "0123456789abcdef" for c in value)):
                raise ValueError("invalid digest")
        for field in ("source_before_count", "source_after_count"):
            if final[field] is not None and (type(final[field]) is not int or final[field] < 0):
                raise ValueError("invalid source count")
        if final["source_bookend_passed"] is not None and type(final["source_bookend_passed"]) is not bool:
            raise ValueError("invalid bookend status")
        if final["receipt_sha256"] is None:
            raise ValueError("missing receipt digest")
        if type(final["receipt_saved"]) is not bool:
            raise ValueError("invalid receipt custody")
        if (type(final["secondary_failure_types"]) is not list or len(final["secondary_failure_types"]) > 8 or
                any(type(item) is not str or len(item) > 80 for item in final["secondary_failure_types"]) or
                type(final["finalization_failure"]) is not str or len(final["finalization_failure"]) > 80):
            raise ValueError("invalid finalization failures")
        if any(type(final[k]) is not str for k in ("failure_type", "failure_phase", "failure_message")):
            raise ValueError("invalid failure detail")
        if final["status"] == "PASS" and (final.get("source_bookend_passed") is not True or
                len(rows) != len(expected_phases) or not final["source_before_sha256"] or
                final["source_before_sha256"] != final["source_after_sha256"] or
                type(final["source_before_count"]) is not int or final["source_before_count"] != EXPECTED_SOURCE_COUNT or
                final["source_before_count"] != final["source_after_count"] or not final["receipt_saved"] or
                bool(final["secondary_failure_types"]) or bool(final["finalization_failure"]) or
                bool(final["failure_type"]) or bool(final["failure_phase"]) or bool(final["failure_message"]) or
                any(row["exit"] != 0 or row["stop_confirmed"] is not True or
                    not all(row["reader_eof"].values()) or not row["readers_closed"] or not row["outputs_closed"] or
                    row["failure_type"] or row["stop_failure_type"] or row["output_failure_type"] for row in rows)):
            raise ValueError("unproved pass")
        return {"status": final["status"], "final": final, "phases": rows}
    except (ValueError, TypeError, KeyError, UnicodeError, json.JSONDecodeError):
        return {"status": "UNKNOWN"}


def parse_native_settlement(lines):
    """An accepted default20 receipt is never a native9 qualification receipt."""
    return parse_settlement(lines, expected_phases=NATIVE_PHASES)


def work_phase_deadline(start, now, label, native_started):
    """One work budget: pre-native1380, native900, margin60; settlement separate."""
    native = label in ("native-build", "native-install", "native-typecheck")
    whole = start + 2340
    if not native:
        if native_started is not None:
            raise ValueError("pre-native phase after native work")
        cutoff = start + 1380
    else:
        if native_started is None:
            if whole - now < 960:
                raise ValueError("native900 plus work margin60 unavailable")
            native_started = now
        cutoff = min(whole - 60, native_started + 900)
    if now < start or now >= cutoff:
        raise ValueError("work group deadline exhausted")
    return cutoff, native_started
