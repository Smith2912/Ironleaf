"""Fail-closed parser for bounded, complete, single-pipe libtest output."""
import re
from cargo_adapter import BEGIN, END

MAX_BYTES = 30 * 1024 * 1024
HEADER = re.compile(rb"^\s*Running (?:unittests|tests/)[^\r\n]* \([^\r\n]*/(?P<exe>[A-Za-z0-9_]+)-[0-9a-f]+\)\s*$")
DOC_HEADER = re.compile(rb"^\s*Doc-tests (?P<exe>[A-Za-z0-9_]+)\s*$")
RUNNING = re.compile(rb"^running ([0-9]+) tests?\s*$")
CASE = re.compile(rb"^test (.+) \.\.\. (ok|ignored|FAILED)\s*$")
RESULT = re.compile(rb"^test result: (ok|FAILED)\. ([0-9]+) passed; ([0-9]+) failed; ([0-9]+) ignored; ([0-9]+) measured; ([0-9]+) filtered out;.*$")


class InvalidLog(ValueError):
    pass


def accept(raw, required, allow_filtered=False, exact_cases=False):
    """required maps executable stems to exact full test names; returns counts.

    Returns case evidence only, never package/source/binary qualification.
    Caller must independently bind pinned command, target inventory and binary
    provenance, source/receipt, group stop, EOF, exact bytes/hash, and provider.
    """
    if not isinstance(raw, bytes) or len(raw) > MAX_BYTES:
        raise InvalidLog("invalid bytes or log cap")
    if not raw.startswith(BEGIN) or not raw.endswith(END + b"0\n"):
        raise InvalidLog("missing or invalid framing")
    body = raw[len(BEGIN):-len(END + b"0\n")]
    if BEGIN in body or END in body or not body.endswith(b"\n"):
        raise InvalidLog("duplicate framing or truncated line")
    if not isinstance(required, dict) or not required:
        raise InvalidLog("invalid required mapping")
    expected = {}
    for key, values in required.items():
        if (not isinstance(key, str) or not re.fullmatch(r"[A-Za-z0-9_]+", key) or
                not isinstance(values, (list, set, tuple)) or not values or
                any(not isinstance(item, str) or not item or "\n" in item or "\r" in item for item in values)):
            raise InvalidLog("invalid required case set")
        expected[key] = set(values)
        if len(expected[key]) != len(values):
            raise InvalidLog("duplicate required case")
    found = {k: set() for k in expected}
    blocks = {k: 0 for k in expected}
    header = None
    active = None
    counts = None
    for line in body.splitlines():
        doc = DOC_HEADER.fullmatch(line)
        if doc:
            if active is not None or header is not None:
                raise InvalidLog("overlapping doc header")
            header = "doc:" + doc.group("exe").decode("ascii")
            continue
        match = HEADER.fullmatch(line)
        if match:
            if active is not None or header is not None:
                raise InvalidLog("overlapping or duplicate header")
            header = match.group("exe").decode("ascii")
            continue
        if line.lstrip().startswith(b"Running "):
            if exact_cases:
                raise InvalidLog("unexpected executable announcement")
            # Cargo can announce unrelated doc-tests; don't infer identity.
            if header is not None or active is not None:
                raise InvalidLog("unexpected executable announcement")
            continue
        match = RUNNING.fullmatch(line)
        if match:
            if header is None or active is not None:
                raise InvalidLog("unattributed block")
            active, header = header, None
            if exact_cases and active not in expected:
                raise InvalidLog("unexpected executable")
            counts = {"declared": int(match.group(1)), b"ok": 0, b"FAILED": 0,
                      b"ignored": 0, "names": set()}
            if active in expected:
                blocks[active] += 1
                if blocks[active] != 1 or counts["declared"] == 0:
                    raise InvalidLog("duplicate or zero required block")
            continue
        match = CASE.fullmatch(line)
        if match:
            if active is None:
                raise InvalidLog("case outside block")
            name, status = match.group(1), match.group(2)
            if name in counts["names"]:
                raise InvalidLog("duplicate case")
            counts["names"].add(name)
            counts[status] += 1
            try:
                name = name.decode("utf-8", errors="strict")
            except UnicodeDecodeError as error:
                raise InvalidLog("invalid case encoding") from error
            if exact_cases and (active not in expected or name not in expected[active]):
                raise InvalidLog("unexpected selected case")
            if active in expected and name in expected[active]:
                if status != b"ok" or name in found[active]:
                    raise InvalidLog("required case failed, ignored or duplicated")
                found[active].add(name)
            continue
        match = RESULT.fullmatch(line)
        if match:
            if active is None:
                raise InvalidLog("summary outside block")
            status = match.group(1)
            passed, failed, ignored, measured, filtered = map(int, match.groups()[1:])
            if (status == b"ok") != (failed == 0):
                raise InvalidLog("summary status contradicts failed count")
            if (len(counts["names"]) != counts["declared"] or
                    passed != counts[b"ok"] or failed != counts[b"FAILED"] or
                    ignored != counts[b"ignored"] or measured != 0 or
                    passed + failed + ignored != counts["declared"]):
                raise InvalidLog("incomplete or inconsistent block")
            if active in expected and (status != b"ok" or not passed or failed or ignored or (filtered and not allow_filtered)):
                raise InvalidLog("required block not fully passed")
            active = counts = None
            continue
        if line.startswith((b"test ", b"test result:", b"running ")):
            raise InvalidLog("malformed libtest line")
    if header is not None or active is not None or any(blocks[k] != 1 or found[k] != expected[k] for k in expected):
        raise InvalidLog("missing or unfinished required block")
    return {k: len(found[k]) for k in expected}
