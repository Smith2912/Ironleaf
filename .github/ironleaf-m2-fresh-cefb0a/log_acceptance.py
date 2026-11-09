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


FULL_IGNORED = frozenset({
    "diagnostic_connection::railway60_tests::railway_real_sixty_seconds_supported_actions_and_graceful_deadline",
})


def accept_full_suite(raw, doctests=False):
    """Closed stdout census; zero-test targets allowed, but never an empty suite.

    The caller binds the exact command and exit/EOF/log identity independently.
    Only the retained wall-clock test may stay ignored. Default doctests are the
    15 frozen compile-fail examples; this does not execute native module docs.
    """
    if not isinstance(raw, bytes) or not raw or len(raw) > MAX_BYTES or not raw.endswith(b"\n"):
        raise InvalidLog("full suite bytes incomplete")
    active = None
    totals = {"passed": 0, "blocks": 0, "ignored": []}
    case_line = re.compile(rb"^test (.+) \.\.\. (ok|FAILED|ignored)(?:, [^\r\n]+)?$")
    for line in raw.splitlines():
        running = RUNNING.fullmatch(line)
        case = case_line.fullmatch(line)
        result = RESULT.fullmatch(line)
        if running:
            if active is not None:
                raise InvalidLog("overlapping full suite blocks")
            active = {"count": int(running[1]), "ok": [], "ignored": [], "names": set()}
        elif case:
            if active is None or case[1] in active["names"] or case[2] == b"FAILED":
                raise InvalidLog("invalid full suite case")
            name = case[1].decode("utf8", "strict")
            active["names"].add(case[1])
            if case[2] == b"ignored":
                if doctests or name not in FULL_IGNORED:
                    raise InvalidLog("unexpected ignored full suite case")
                active["ignored"].append(name)
            else:
                if doctests and not name.endswith(" - compile fail"):
                    raise InvalidLog("unreviewed executable doctest")
                active["ok"].append(name)
        elif result:
            if active is None:
                raise InvalidLog("orphan full suite summary")
            passed, failed, ignored, measured, filtered = map(int, result.groups()[1:])
            if (result[1] != b"ok" or failed or measured or filtered or
                    passed != len(active["ok"]) or ignored != len(active["ignored"]) or
                    passed + ignored != active["count"]):
                raise InvalidLog("full suite count or outcome mismatch")
            totals["passed"] += passed
            totals["ignored"].extend(active["ignored"])
            totals["blocks"] += 1
            active = None
        elif line.startswith((b"running ", b"test result:", b"test ")):
            raise InvalidLog("malformed full suite record")
    if active is not None or not totals["blocks"] or not totals["passed"]:
        raise InvalidLog("missing full suite completion")
    if doctests and totals["passed"] != 15:
        raise InvalidLog("default compile-fail doctest census changed")
    return totals

import json
import hashlib
import base64

def accept_native_list(raw, case):
    if (not isinstance(raw, bytes) or not raw.endswith(b"\n") or b"\r" in raw or len(raw) > 1024**2 or
            [line for line in raw.splitlines() if line] != [(case + ": test").encode(), b"1 test, 0 benchmarks"]):
        raise InvalidLog("native exact discovery mismatch")


def accept_native_execution(raw, case):
    if not isinstance(raw, bytes) or not raw.endswith(b"\n") or b"\r" in raw or len(raw) > 1024**2:
        raise InvalidLog("native execution bytes")
    running = []; cases = []; results = []
    for line in raw.splitlines():
        if RUNNING.fullmatch(line): running.append(int(RUNNING.fullmatch(line)[1]))
        elif CASE.fullmatch(line): cases.append(CASE.fullmatch(line).groups())
        elif RESULT.fullmatch(line): results.append(RESULT.fullmatch(line).groups())
        elif line.startswith((b"running ", b"test ", b"test result:")):
            raise InvalidLog("native malformed libtest record")
    if running != [1] or cases != [(case.encode(), b"ok")] or len(results) != 1:
        raise InvalidLog("native zero/extra/ignored/failed case")
    outcome, passed, failed, ignored, measured, _filtered = results[0]
    if outcome != b"ok" or [int(v) for v in (passed, failed, ignored, measured)] != [1, 0, 0, 0]:
        raise InvalidLog("native exact case summary")
    return 1


def parse_loader_evidence(raw, pid, image, provider):
    """Conservative dedicated glibc files/libs trace, not kernel map attestation.

    Search attempts are never positive image evidence. Only declared owned
    crypto images and a finite system runtime list may create/init link maps.
    Unknown grammar fails rather than being guessed into a mapping receipt.
    """
    if not isinstance(raw, bytes) or not raw or len(raw) > 1024**2 or not raw.endswith(b"\n") or b"\x00" in raw:
        raise InvalidLog("loader stream incomplete/oversize")
    if type(pid) is not int or pid <= 0:
        raise InvalidLog("loader process identity")
    libraries = provider["libraries"]
    owned = {PathValue["path"]: name for name, PathValue in libraries.items()}
    sonames = {name + ".so.3": name for name in libraries}
    system_names = {"libc.so.6", "libm.so.6", "libgcc_s.so.1", "libpthread.so.0", "libdl.so.2", "librt.so.1", "ld-linux-x86-64.so.2", "libstdc++.so.6"}
    system_directories = {"/lib/x86_64-linux-gnu", "/usr/lib/x86_64-linux-gnu", "/lib64", "/usr/lib64"}
    maps = {}; inits = {}; finis = {}; initialized = 0; transferred = 0
    def object_name(value, init=False):
        if value in owned: return owned[value]
        if not init and value in sonames: return sonames[value]
        leaf = value.rsplit("/", 1)[-1]
        if leaf in system_names and ((not init and "/" not in value) or value.rsplit("/", 1)[0] in system_directories):
            return "system:" + leaf
        raise InvalidLog("unqualified/ambiguous native or transitive image")
    for raw_line in raw.splitlines():
        match = re.fullmatch(rb"\s*([0-9]+):\s?(.*)", raw_line)
        if not match or int(match[1]) != pid:
            raise InvalidLog("loader wrong/missing PID")
        line = match[2].decode("ascii", "strict").strip()
        if not line: continue
        generated = re.fullmatch(r"file=(\S+) \[0\];\s+generating link map", line)
        init = re.fullmatch(r"calling init:\s+(\S+)", line)
        fini = re.fullmatch(r"calling fini:\s+(\S+)(?: \[0\])?", line)
        if generated:
            name = object_name(generated[1]); maps[name] = maps.get(name, 0) + 1
            if maps[name] != 1: raise InvalidLog("duplicate/aliased loader image")
        elif init:
            name = object_name(init[1], init=True); inits[name] = inits.get(name, 0) + 1
            if inits[name] != 1: raise InvalidLog("duplicate loader init")
        elif line == "calling fini:  [0]" or re.fullmatch(r"calling fini:\s*\[0\]", line):
            # The main executable's glibc l_name can be empty. This does not
            # supply a library mapping/init or physical close receipt.
            pass
        elif fini:
            name = object_name(fini[1], init=True); finis[name] = finis.get(name, 0) + 1
        elif line.startswith("initialize program:"):
            if line.split(":", 1)[1].strip() != image: raise InvalidLog("loader wrong test ELF")
            initialized += 1
        elif line.startswith("transferring control:"):
            if line.split(":", 1)[1].strip() != image: raise InvalidLog("loader wrong executable control")
            transferred += 1
        elif re.fullmatch(r"find library=\S+ \[0\]; searching", line):
            pass
        elif line.startswith(("search path=", "search cache=", "trying file=")):
            pass
        elif re.fullmatch(r"file=\S+ \[0\];\s+needed by \S+ \[0\]", line):
            pass
        elif re.fullmatch(r"dynamic: 0x[0-9a-f]+\s+base: 0x[0-9a-f]+\s+size: 0x[0-9a-f]+", line):
            pass
        elif re.fullmatch(r"entry: 0x[0-9a-f]+\s+phdr: 0x[0-9a-f]+\s+phnum: +[0-9]+", line):
            pass
        else:
            raise InvalidLog("unsupported loader trace grammar")
    if initialized != 1 or transferred != 1 or maps.get("libcrypto") != 1 or inits.get("libcrypto") != 1 or finis.get("libcrypto") != 1:
        raise InvalidLog("loader map/init/fini or program completion missing")
    if any(name in maps or name in inits for name in ("libssl",)) and (maps.get("libssl") != 1 or inits.get("libssl") != 1 or finis.get("libssl") != 1):
        raise InvalidLog("incomplete declared SSL image")
    return {"pid": pid, "image": image, "crypto_path": libraries["libcrypto"]["path"], "crypto_sha256": libraries["libcrypto"]["sha256"], "mapped_objects": sorted(maps), "classification": "glibc-loader-reported-map-init; not /proc/continuous mapping or shared-C proof"}


def native_records(raw):
    """Decode complete bounded dedicated streams; child text is base64 data."""
    if not isinstance(raw, bytes) or len(raw) > MAX_BYTES or not raw.endswith(b"\n"):
        raise InvalidLog("native phase raw framing")
    from receipt_logic import unique_pairs
    streams = {}; records = []; active = None; chunks = []; index = 0
    prefixes = (b"IRONLEAF_NATIVE_RAW_V1 ", b"IRONLEAF_NATIVE_CHUNK_V1 ", b"IRONLEAF_NATIVE_RAW_END_V1 ")
    for line in raw.splitlines():
        prefix = next((p for p in prefixes if line.startswith(p)), None)
        if prefix:
            value = json.loads(line[len(prefix):], object_pairs_hook=unique_pairs)
            key = (value.get("stem"), value.get("channel"))
            if prefix == prefixes[0]:
                if active is not None or key in streams or set(value) != {"stem", "channel", "bytes", "sha256", "chunks"} or type(value["bytes"]) is not int or not 0 <= value["bytes"] <= 1024**2 or value["chunks"] != (value["bytes"]+3071)//3072:
                    raise InvalidLog("native stream header")
                active = value; chunks = []; index = 0
            elif prefix == prefixes[1]:
                if active is None or key != (active["stem"], active["channel"]) or set(value) != {"stem", "channel", "index", "data"} or value["index"] != index:
                    raise InvalidLog("native stream chunk order")
                part = base64.b64decode(value["data"], validate=True)
                if not part or len(part) > 3072: raise InvalidLog("native chunk length")
                chunks.append(part); index += 1
                if sum(map(len, chunks)) > active["bytes"]: raise InvalidLog("native chunk overflow")
            else:
                if active is None or key != (active["stem"], active["channel"]) or set(value) != {"stem", "channel", "sha256"}:
                    raise InvalidLog("native stream end")
                data = b"".join(chunks)
                if index != active["chunks"] or len(data) != active["bytes"] or hashlib.sha256(data).hexdigest() != active["sha256"] or value["sha256"] != active["sha256"]:
                    raise InvalidLog("native stream digest/closure")
                streams[key] = data; active = None
        elif line.startswith((b"IRONLEAF_NATIVE_CASE_V1 ", b"IRONLEAF_NATIVE_DOMAIN_V1 ", b"IRONLEAF_NATIVE_ENTRY_V1 ")):
            if active is not None: raise InvalidLog("native record inside stream")
            kind, value = line.split(b" ", 1)
            records.append((kind.decode("ascii"), json.loads(value, object_pairs_hook=unique_pairs)))
    if active is not None: raise InvalidLog("native incomplete dedicated stream")
    return streams, records


def check_native_build_record(streams, run, row, source_root, base, image, entry=False):
    from pathlib import Path
    from receipt_logic import unique_pairs
    cargo = str(Path(base) / "rustup/toolchains/1.99.0-x86_64-unknown-linux-gnu/bin/cargo")
    common = [cargo, "build" if entry else "test", "--manifest-path", str(Path(source_root) / row["manifest"]), "-p", row["package"]]
    expected = common + (["--bin", row["bin"]] if entry else ["--lib"]) + ["--features", row["feature"]]
    expected += (["--release"] if entry else []) + ["--locked", "--offline", "-j1"] + ([] if entry else ["--no-run"]) + ["--message-format=json"]
    if run["argv"] != expected or run["exit"] != 0 or run["reader_eof"] != {"stdout": True, "stderr": True}:
        raise InvalidLog("native build exact command/closure")
    for channel in ("stdout", "stderr"):
        data = streams.get((run["stem"], channel))
        if data is None or len(data) != run["logs"][channel]["size"] or hashlib.sha256(data).hexdigest() != run["logs"][channel]["sha256"]:
            raise InvalidLog("native build raw identity")
    found = []; finished = 0
    target = row["bin"] if entry else row["exe"]
    for line in streams[(run["stem"], "stdout")].splitlines():
        obj = json.loads(line, object_pairs_hook=unique_pairs)
        if obj.get("reason") not in ("compiler-message", "compiler-artifact", "build-script-executed", "build-finished"):
            raise InvalidLog("native Cargo record kind")
        if obj["reason"] == "build-finished":
            if obj.get("success") is not True: raise InvalidLog("native Cargo failure")
            finished += 1
        if obj["reason"] == "compiler-message" and obj.get("message", {}).get("level") == "error":
            raise InvalidLog("native Cargo diagnostic failure")
        if obj["reason"] == "compiler-artifact" and obj.get("executable") and obj.get("target", {}).get("name") == target:
            if (obj.get("manifest_path") != str(Path(source_root) / row["artifact_manifest"]) or
                    obj["target"].get("kind") != (["bin"] if entry else ["lib"]) or
                    sorted(obj.get("features", [])) != row["artifact_features"] or
                    obj.get("profile", {}).get("test") is not (not entry) or obj["executable"] != image["path"]):
                raise InvalidLog("native Cargo artifact feature/source/ELF binding")
            found.append(obj)
    directory = Path(base) / "target" / ("release" if entry else "debug/deps")
    path = Path(image["path"])
    if (path.parent != directory or (path.name != target if entry else not re.fullmatch(re.escape(target)+r"-[0-9a-f]+", path.name)) or
            not re.fullmatch(r"[0-9a-f]{64}", image["sha256"]) or finished != 1 or len(found) != 1):
        raise InvalidLog("native compiler artifact census/path")


def accept_native_domain(raw, rows, provider, source, tree, source_root, base):
    streams, records = native_records(raw)
    cases = [r for kind, r in records if kind == "IRONLEAF_NATIVE_CASE_V1"]
    domains = [r for kind, r in records if kind == "IRONLEAF_NATIVE_DOMAIN_V1"]
    if any(kind not in ("IRONLEAF_NATIVE_CASE_V1", "IRONLEAF_NATIVE_DOMAIN_V1") for kind, _ in records) or len(cases) != len(rows) or len(domains) != 1 or [r["case"] for r in cases] != [r["case"] for r in rows]:
        raise InvalidLog("native exact domain census/order")
    summary = domains[0]
    digest = hashlib.sha256(json.dumps(provider, sort_keys=True, separators=(",", ":"), ensure_ascii=True).encode()).hexdigest()
    if summary["source"] != source or summary["tree"] != tree or summary["domain"] != rows[0]["domain"] or summary["passed"] != len(rows) or summary["provider_sha256"] != digest:
        raise InvalidLog("native domain identity/provider")
    check_native_build_record(streams, summary["build"], rows[0], source_root, base, cases[0]["image"])
    identities = []
    for case, row in zip(cases, rows):
        if case["domain"] != row["domain"] or case["evidence_class"] != row["evidence_class"] or case["run_ignored"] is not row["run_ignored"] or case["passed"] != 1 or case["image"]["sha256"] != summary["test_elf_sha256"]:
            raise InvalidLog("native case binding")
        for name in ("execution", "discovery"):
            run = case[name]
            if run["exit"] != 0 or run["reader_eof"] != {"stdout": True, "stderr": True}:
                raise InvalidLog("native child closure")
            for channel in ("stdout", "stderr"):
                data = streams.get((run["stem"], channel))
                if data is None or len(data) != run["logs"][channel]["size"] or hashlib.sha256(data).hexdigest() != run["logs"][channel]["sha256"]:
                    raise InvalidLog("native child raw identity")
        accept_native_list(streams[(case["discovery"]["stem"], "stdout")], row["case"])
        accept_native_execution(streams[(case["execution"]["stem"], "stdout")], row["case"])
        identity = case["execution"]["identity"]
        if any(type(identity.get(k)) is not int or identity[k] <= 0 for k in ("pid", "start", "ppid", "group", "session")):
            raise InvalidLog("native exact process identity")
        identities.append((identity["pid"], identity["start"]))
        image = case["image"]["path"]
        expected_argv = [image, row["case"], "--exact", "--test-threads=1"] + (["--ignored"] if row["run_ignored"] else [])
        if case["execution"]["argv"] != expected_argv or case["discovery"]["argv"] != [image, row["case"], "--exact", "--list"]:
            raise InvalidLog("native executable/selector/ignored argv")
        if row["domain"] != "components":
            loader = case.get("loader"); data = streams.get((loader["stream_stem"], "loader")) if loader else None
            if data is None or len(data) != loader["raw"]["size"] or hashlib.sha256(data).hexdigest() != loader["raw"]["sha256"] or loader["raw"]["mode"] & 0o077 or loader["raw"]["path"].rsplit("/", 1)[-1] != "trace." + str(identity["pid"]):
                raise InvalidLog("missing dedicated loader stream")
            if parse_loader_evidence(data, identity["pid"], case["image"]["path"], provider) != loader["evidence"]:
                raise InvalidLog("loader evidence disagreement")
        elif "loader" in case:
            raise InvalidLog("synthetic component relabeled native mapping")
    if len(set(identities)) != len(identities): raise InvalidLog("native process reused")
    return {"domain": rows[0]["domain"], "passed": len(cases), "processes": identities}


def accept_native_entry(raw, row, source, base, tree, source_root):
    streams, records = native_records(raw)
    if len(records) != 1 or records[0][0] != "IRONLEAF_NATIVE_ENTRY_V1":
        raise InvalidLog("entry exact record census")
    value = records[0][1]
    if value.get("source") != source or value.get("tree") != tree or value.get("launched") is not False:
        raise InvalidLog("entry source/launch boundary")
    from pathlib import Path
    expected = str(Path(base) / "target/release" / row["bin"])
    if value["image"]["path"] != expected or not re.fullmatch(r"[0-9a-f]{64}", value["image"]["sha256"]):
        raise InvalidLog("entry exact ELF identity")
    check_native_build_record(streams, value["build"], row, source_root, base, value["image"], entry=True)
    for run in (value["build"], value["elf"]["raw"]):
        if run["exit"] != 0 or run["reader_eof"] != {"stdout": True, "stderr": True} or run["argv"][0] == expected:
            raise InvalidLog("entry executable launched or inspection incomplete")
        for channel in ("stdout", "stderr"):
            data = streams.get((run["stem"], channel))
            if data is None or len(data) != run["logs"][channel]["size"] or hashlib.sha256(data).hexdigest() != run["logs"][channel]["sha256"]:
                raise InvalidLog("entry raw inspection evidence")
    argv = value["elf"]["raw"]["argv"]
    text = streams[(value["elf"]["raw"]["stem"], "stdout")]
    if argv[-1] != expected or Path(argv[0]).name != "readelf" or b"ELF64" not in text or b"X86-64" not in text or b"Requesting program interpreter:" not in text:
        raise InvalidLog("entry static ELF inspection scope")
    return {"launched": False, "image": value["image"], "needed": value["elf"]["needed"]}


def accept_scratch_suite(raw, required):
    """Whole excluded default LIB suite plus exact affected-regression presence."""
    result = accept_full_suite(raw)
    if result['ignored']:
        raise InvalidLog('scratch suite must not ignore cases')
    if not isinstance(required, (list, tuple)) or not required or len(set(required)) != len(required):
        raise InvalidLog('scratch regression census')
    lines = raw.splitlines()
    for case in required:
        if lines.count(('test '+case+' ... ok').encode()) != 1:
            raise InvalidLog('missing/duplicate scratch regression')
    return result
