"""Bounded exact test discovery followed by exact execution within owned group."""
import json, os, re, subprocess, sys
from pathlib import Path
# The launcher verifies the complete bundle before this isolated child starts.
# Isolated Python does not add the script directory to sys.path.
sys.path.insert(0, str(Path(os.path.abspath(__file__)).parent))
from log_acceptance import HEADER
BEGIN=b'IRONLEAF_FOCUSED_BEGIN_V1\n'; END=b'IRONLEAF_FOCUSED_END_V1\n'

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

def validate_selection(rows):
    if len(rows) != 78 or len({(r['exe'], r['case']) for r in rows}) != 78:
        raise ValueError('invalid selection')
    counts = [0, 0, 0, 0]
    for r in rows:
        if r['exe'] != r['package'].replace('-', '_'):
            raise ValueError('executable binding')
        if r['package'] == 'ironleaf-integration' and r['manifest'] == 'Cargo.toml':
            if r['target'] == ['--lib']: counts[0] += 1
            elif r['target'] == ['--lib', '--features', 'shared-snapshot-renderer']: counts[1] += 1
            else: raise ValueError('integration feature binding')
        elif r['package'] == 'ironleaf-host' and r['manifest'] == 'Cargo.toml' and r['target'] == ['--lib', '--features', 'shared-play']:
            counts[2] += 1
        elif r['package'] == 'ironleaf-auth-admission-candidate' and r['manifest'] == 'scratch/auth-admission-candidate/Cargo.toml' and r['target'] == ['--lib']:
            counts[3] += 1
        else: raise ValueError('package manifest feature binding')
    if counts != [29, 28, 14, 7]: raise ValueError('selection matrix')


def main():
    if len(sys.argv)!=2:return 64
    data=json.loads(Path(__file__).with_name('focused_cases.json').read_text())
    rows=data['cases']; out=sys.stdout.buffer
    validate_selection(rows)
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
