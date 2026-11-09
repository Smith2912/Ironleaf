"""Synthetic parser checks only; no native library or compiler is loaded."""
import unittest
from cargo_adapter import BEGIN, END
from log_acceptance import InvalidLog, accept

CASE = "ffi::tests::qualified_native_worker_pairs_and_retained_cfb8_fixture"
EXPECTED = {"ironleaf_native_offline_candidate": [CASE]}

def sample(case=CASE, result="ok", count=1):
    return (BEGIN + b"     Running unittests src/lib.rs (/tmp/ironleaf_native_offline_candidate-abcdef01)\n\n" +
            f"running {count} test\ntest {case} ... {result}\ntest result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 2 filtered out; finished in 0.01s\n".encode() + END + b"0\n")

class NativeCaseGateTests(unittest.TestCase):
    def test_exact_synthetic_provider_case(self):
        accept(sample(), EXPECTED, allow_filtered=True, exact_cases=True)

    def test_missing_wrong_or_ignored_provider_case_refuses(self):
        for raw in (sample(case="wrong"), sample(result="ignored"), sample(count=0)):
            with self.subTest(raw=raw), self.assertRaises(InvalidLog):
                accept(raw, EXPECTED, allow_filtered=True, exact_cases=True)

ALLOCATOR_CASES = [
    "session_pipeline::connection_generation_tests::generation_never_wraps_or_reuses_after_exhaustion",
    "session_pipeline::connection_generation_tests::concurrent_allocations_are_distinct",
]

class AllocatorCaseGateTests(unittest.TestCase):
    def test_two_exact_cases_and_zero_test_refusal(self):
        header = BEGIN + b"     Running unittests src/lib.rs (/tmp/ironleaf_playtest_host-abcdef01)\n\n"
        cases = "".join(f"test {case} ... ok\n" for case in ALLOCATOR_CASES).encode()
        summary = b"test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 3 filtered out; finished in 0.01s\n"
        accept(header + b"running 2 tests\n" + cases + summary + END + b"0\n",
               {"ironleaf_playtest_host": ALLOCATOR_CASES}, allow_filtered=True, exact_cases=True)
        zero = header + b"running 0 tests\ntest result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 3 filtered out; finished in 0.01s\n" + END + b"0\n"
        with self.assertRaises(InvalidLog):
            accept(zero, {"ironleaf_playtest_host": ALLOCATOR_CASES}, allow_filtered=True, exact_cases=True)


# Everything below is a Python model. No Rust ELF/native library is executed.
import ast
import contextlib
import copy
import hashlib
import io
import json
import os
from pathlib import Path
import sys
import tempfile
import time
from types import SimpleNamespace
from unittest import mock
import native_adapter as native
from log_acceptance import (accept_native_list, accept_native_execution,
                            parse_loader_evidence, native_records, accept_native_domain,
                            accept_native_entry)
from receipt_logic import (EXPECTED_SOURCE, EXPECTED_TREE, EXPECTED_PHASES,
                           NATIVE_PHASES, NATIVE_SECONDS, encode_settlement,
                           parse_settlement, parse_native_settlement, canonical)

HERE = Path(__file__).resolve().parent


def loader_sample(pid=42, image="/owned/test-elf"):
    lines = ["file=libcrypto.so.3 [0]; generating link map",
             "dynamic: 0x01  base: 0x02  size: 0x03",
             "entry: 0x00  phdr: 0x02  phnum: 10",
             "calling init: /owned/openssl/lib/libcrypto.so.3",
             "initialize program: " + image, "transferring control: " + image,
             "calling fini:  [0]", "calling fini: /owned/openssl/lib/libcrypto.so.3 [0]"]
    return ("".join(f" {pid}:\t{line}\n" for line in lines)).encode()


def provider_sample():
    return {"libraries": {name: {"path": "/owned/openssl/lib/" + name + ".so.3", "sha256": "a" * 64}
                           for name in ("libcrypto", "libssl")}}


class SealDiagnosticTests(unittest.TestCase):
    def test_role_caps_boundaries_and_safe_failure_text(self):
        expected = {
            "libcrypto_image": (256*1024**2, "openssl/lib/libcrypto.so.3"),
            "libssl_image": (256*1024**2, "openssl/lib/libssl.so.3"),
            "openssl_header": (1024**2, "openssl/include/openssl/opensslv.h"),
            "openssl_archive": (54000000, "openssl-3.5.9.tar.gz"),
            "openssl_makefile": (8*1024**2, "openssl-3.5.9/Makefile"),
            "openssl_configdata": (4*1024**2, "openssl-3.5.9/configdata.pm"),
            "tool_gcc": (256*1024**2, "gcc"), "tool_cc": (256*1024**2, "cc"),
            "tool_make": (256*1024**2, "make"),
        }
        self.assertEqual(native.PROVIDER_SEAL_ROLES, expected)
        for role, (limit, leaf) in expected.items():
            native.check_sealed_file_start(SimpleNamespace(st_mode=0o100600, st_size=limit), limit, role)
            for mode, kind in ((0o100600, "regular"), (0o040700, "directory"),
                               (0o010600, "fifo"), (0o140600, "socket"),
                               (0o020600, "character"), (0o060600, "block"),
                               (0o120777, "symlink"), (0, "other")):
                for size in (limit+1, 2**64-1, 2**64, -1):
                    if kind == "regular" and size == -1:
                        continue
                    info = SimpleNamespace(st_mode=mode, st_size=size)
                    with self.assertRaises(ValueError) as caught:
                        native.check_sealed_file_start(info, limit, role)
                    message = str(caught.exception)
                    self.assertLessEqual(len(message.encode("ascii")), 240)
                    self.assertEqual(json.loads(message), {
                        "role": role, "predicate": "initial_size_exceeds_limit" if kind == "regular" else "nonregular",
                        "kind": kind, "size": size if 0 <= size < 2**64 else None,
                        "limit": limit, "leaf": leaf})
                    with self.assertRaisesRegex(ValueError, "^") as repeated:
                        native.check_sealed_file_start(info, limit, role)
                    self.assertEqual(str(repeated.exception), message)
        info = SimpleNamespace(st_mode=0o040700, st_size=0)
        for role in ("/private/secret\nprose", [], 7):
            with self.assertRaisesRegex(ValueError, "^invalid provider seal role$"):
                native.check_sealed_file_start(info, native.MIB, role)
        with self.assertRaisesRegex(ValueError, "^invalid provider seal limit$"):
            native.check_sealed_file_start(info, native.MIB+1, "openssl_header")
        with self.assertRaisesRegex(ValueError, "^invalid sealed file$"):
            native.check_sealed_file_start(info, native.MIB)

    @contextlib.contextmanager
    def descriptor_model(self, info, chunks=(), last=None, path_info=None):
        # Synthetic FD only; no library/compiler is opened or executed.
        with contextlib.ExitStack() as stack:
            stack.enter_context(mock.patch.object(native, "no_link_parents", side_effect=lambda p,r: Path(p)))
            stack.enter_context(mock.patch.object(os, "O_NOFOLLOW", 0x20000, create=True))
            stack.enter_context(mock.patch.object(os, "O_NONBLOCK", 0x800, create=True))
            opened = stack.enter_context(mock.patch.object(os, "open", return_value=91))
            stack.enter_context(mock.patch.object(os, "fstat", side_effect=[info, last or info]))
            read = stack.enter_context(mock.patch.object(os, "read", side_effect=list(chunks)))
            stack.enter_context(mock.patch.object(os, "lstat", return_value=path_info or info))
            closed = stack.enter_context(mock.patch.object(os, "close"))
            yield opened, read, closed

    def test_initial_refusal_precedes_read_and_closes_fd(self):
        for mode, size, predicate in ((0o040700, 0, "nonregular"),
                                      (0o100600, native.MIB+1, "initial_size_exceeds_limit")):
            with self.descriptor_model(SimpleNamespace(st_mode=mode, st_size=size)) as (opened, read, closed):
                with self.assertRaises(ValueError) as caught:
                    native.snapshot("/private/secret", "/private", native.MIB, role="openssl_header")
                self.assertEqual(json.loads(str(caught.exception))["predicate"], predicate)
                self.assertNotIn("private", str(caught.exception))
                read.assert_not_called(); closed.assert_called_once_with(91)
                self.assertEqual(opened.call_args.args[1], os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK)

    def test_success_metadata_and_remaining_snapshot_guards_unchanged(self):
        info = SimpleNamespace(st_mode=0o100600, st_size=4, st_dev=1, st_ino=2,
                               st_mtime_ns=3, st_ctime_ns=4)
        for role in (None, "openssl_header"):
            with self.descriptor_model(info, (b"data", b"")) as (_, read, closed):
                value = native.snapshot("safe-leaf", ".", native.MIB, role=role)
                self.assertEqual(value, {"path": "safe-leaf", "dev": 1, "ino": 2, "size": 4,
                    "mtime_ns": 3, "ctime_ns": 4, "mode": 0o100600,
                    "sha256": hashlib.sha256(b"data").hexdigest()})
                self.assertEqual(read.call_args_list[0].args, (91, native.MIB))
                closed.assert_called_once_with(91)
        replaced = SimpleNamespace(**dict(vars(info), st_ino=9))
        changed = SimpleNamespace(**dict(vars(info), st_ctime_ns=9))
        for chunks, last, path_info, message in (
            ((b"data!",), info, info, "sealed file cap"),
            ((b"data", b""), changed, info, "sealed file changed"),
            ((b"data", b""), info, replaced, "sealed path replacement")):
            with self.descriptor_model(info, chunks, last, path_info) as (_, _, closed):
                with self.assertRaisesRegex(ValueError, "^"+message+"$"):
                    native.snapshot("safe-leaf", ".", 4 if message == "sealed file cap" else native.MIB,
                                    role=None if message == "sealed file cap" else "openssl_header")
                closed.assert_called_once_with(91)
        with tempfile.TemporaryDirectory() as tmp:
            with self.assertRaisesRegex(ValueError, "path escapes owned root"):
                native.no_link_parents(Path(tmp).parent/"outside", tmp)

    def test_nine_provider_callers_and_system_tool_route(self):
        with tempfile.TemporaryDirectory() as tmp:
            base = Path(tmp)/"owned"; base.mkdir()
            system = Path(tmp)/"system"; system.mkdir()
            tool = system/"modeled-tool"; tool.write_bytes(b"model only")
            original_lstat = os.lstat
            link = SimpleNamespace(st_mode=0o120777, st_dev=1, st_ino=2, st_mtime_ns=3, st_ctime_ns=4)
            calls = []
            def sealed(path, root, maximum=256*native.MIB, *, role=None):
                calls.append((Path(path), Path(root), maximum, role))
                return {"path": str(path), "sha256": native.ARCHIVE_SHA}
            def lstat(path, *args, **kwargs):
                return link if str(path).endswith(("libcrypto.so", "libssl.so")) else original_lstat(path,*args,**kwargs)
            with mock.patch.object(native, "snapshot", side_effect=sealed), mock.patch.object(os, "lstat", side_effect=lstat), mock.patch.object(os, "readlink", side_effect=lambda p:Path(p).name+".3"), mock.patch.object(native.shutil, "which", return_value=str(tool)), mock.patch.object(Path, "read_bytes", return_value=b"OpenSSL 3.5.9"):
                value = native.provider_snapshot(base)
            self.assertEqual([c[3] for c in calls], list(native.PROVIDER_SEAL_ROLES))
            self.assertEqual([(c[2], c[3]) for c in calls[4:6]],
                             [(8*native.MIB, "openssl_makefile"), (4*native.MIB, "openssl_configdata")])
            for path, root, limit, role in calls:
                self.assertEqual(limit, native.PROVIDER_SEAL_ROLES[role][0])
                self.assertEqual(root, system.resolve() if role.startswith("tool_") else base)
                self.assertEqual(path, tool.resolve() if role.startswith("tool_") else base/native.PROVIDER_SEAL_ROLES[role][1])
            self.assertEqual(set(value), {"schema", "archive", "header", "libraries", "build_lineage", "available_build_tools", "configure", "version_evidence"})

    def test_failure_keeps_receipt_schema_and_never_publishes_seal(self):
        with self.assertRaises(ValueError) as caught:
            native.check_sealed_file_start(SimpleNamespace(st_mode=0o100600, st_size=8*native.MIB+1), 8*native.MIB, "openssl_makefile")
        message = str(caught.exception)
        with tempfile.TemporaryDirectory() as tmp:
            with mock.patch.object(native, "provider_snapshot", side_effect=ValueError(message)):
                with self.assertRaisesRegex(ValueError, "initial_size_exceeds_limit"):
                    native.seal_provider(tmp)
            self.assertFalse((Path(tmp)/"evidence/native_provider.json").exists())
        saved = {"status": "FAIL", "source": EXPECTED_SOURCE, "tree": EXPECTED_TREE,
                 "events": [], "failure": {"type": "ValueError", "phase": "native-install:provider-seal", "message": message}}
        result = parse_native_settlement(encode_settlement(saved, "d"*64, True))
        self.assertEqual(result["status"], "FAIL")
        self.assertEqual(result["final"]["failure_message"], message)
        self.assertEqual(result["final"]["failure_phase"], "native-install:provider-seal")


    def test_observed_makefile_bound_is_role_specific(self):
        # Initial metadata check only: no multi-megabyte file or native execution.
        observed = SimpleNamespace(st_mode=0o100600, st_size=6835666)
        native.check_sealed_file_start(observed, 8*native.MIB, "openssl_makefile")
        native.check_sealed_file_start(SimpleNamespace(st_mode=0o100600, st_size=8*native.MIB),
                                       8*native.MIB, "openssl_makefile")
        for role, limit, size in (("openssl_configdata", 4*native.MIB, 6835666),
                                  ("openssl_configdata", 4*native.MIB, 4*native.MIB+1),
                                  ("openssl_makefile", 8*native.MIB, 8*native.MIB+1)):
            with self.assertRaises(ValueError) as caught:
                native.check_sealed_file_start(SimpleNamespace(st_mode=0o100600, st_size=size), limit, role)
            self.assertEqual(json.loads(str(caught.exception))["predicate"], "initial_size_exceeds_limit")
        with self.assertRaisesRegex(ValueError, "^invalid provider seal limit$"):
            native.check_sealed_file_start(observed, 8*native.MIB, "openssl_configdata")
        with self.assertRaises(ValueError) as caught:
            native.check_sealed_file_start(SimpleNamespace(st_mode=0o040700, st_size=6835666),
                                           8*native.MIB, "openssl_makefile")
        self.assertEqual(json.loads(str(caught.exception))["predicate"], "nonregular")


class LoaderRetentionTests(unittest.TestCase):
    def context_facts(self):
        row=dict(native.cases_manifest()["cases"][-2])
        execution={"identity":{"pid":42,"start":99,"ppid":7,"group":7,"session":7}}
        image={"path":"/owned/test-elf","dev":1,"ino":2,"size":3,"mtime_ns":4,
               "ctime_ns":5,"mode":0o100700,"sha256":"e"*64}
        return row,execution,image,provider_sample()

    @contextlib.contextmanager
    def modeled_loader(self, raw):
        with tempfile.TemporaryDirectory() as tmp:
            base = Path(tmp); directory = base/"loader-fixture"; directory.mkdir()
            path = directory/"trace.42"; path.write_bytes(raw); path.chmod(0o600)
            with mock.patch.object(os, "O_NOFOLLOW", getattr(os,"O_NOFOLLOW",0), create=True), mock.patch.object(os, "O_NONBLOCK", getattr(os,"O_NONBLOCK",0), create=True):
                yield base, directory, path

    def test_rejected_loader_retains_exact_raw_and_no_acceptance(self):
        # The adapter must emit the sealed trace even when grammar refuses.
        raw = loader_sample()+b" 42:\tunsupported/private-secret-prose\n"
        with self.modeled_loader(raw) as (base, directory, path):
            row,execution,image,provider = self.context_facts()
            # Real tiny-file snapshot/read custody; model only POSIX mode bits
            # on Windows, whose stat exposes 0666 for a writable regular file.
            original_snapshot = native.snapshot
            def snapshot(*args, **kwargs):
                result = original_snapshot(*args, **kwargs)
                if os.name == "nt": result["mode"] = 0o100600
                return result
            original_read = native.sealed_loader_bytes
            def read(path, base, sealed):
                actual = dict(sealed)
                if os.name == "nt": actual["mode"] = os.stat(path).st_mode
                return original_read(path, base, actual)
            def capture(argv, env, root, stem, *args, **kwargs):
                if stem.endswith("-list"):
                    return {"stdout":(row["case"]+": test\n1 test, 0 benchmarks\n").encode()}, {}
                path.rename(directory/"old-trace")
                # run_domain owns the dedicated loader directory creation.
                target=base/"evidence/loader-fixture"; (target/"trace.42").write_bytes(raw)
                (target/"trace.42").chmod(0o600)
                return {"stdout":b"\nrunning 1 test\ntest "+row["case"].encode()+b" ... ok\n\ntest result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 19 filtered out; finished in 0.10s\n\n"}, execution
            (base/"evidence").mkdir(); output=io.StringIO(); errors=io.StringIO()
            with mock.patch.object(native,"cases_manifest",return_value={"cases":[row]}), mock.patch.object(native,"build_test",return_value=(image,{})), mock.patch.object(native,"inspect_elf",return_value={"needed":["libcrypto.so.3"]}), mock.patch.object(native,"check_provider",return_value=provider), mock.patch.object(native,"capture",side_effect=capture), mock.patch.object(native,"snapshot",side_effect=lambda p,*a,**k: image if str(p)==image["path"] else snapshot(p,*a,**k)), mock.patch.object(native,"sealed_loader_bytes",side_effect=read), contextlib.redirect_stdout(output), contextlib.redirect_stderr(errors):
                with self.assertRaises(InvalidLog):
                    native.run_domain("modeled-cargo", "fixture", base, base)
            streams, records = native_records(output.getvalue().encode())
            self.assertEqual(streams, {("fixture-0","loader"):raw})
            self.assertEqual(records, [])
            for marker in ("IRONLEAF_NATIVE_CASE_V1", "IRONLEAF_NATIVE_DOMAIN_V1", "IRONLEAF_NATIVE_ACCEPTED_V1"):
                self.assertNotIn(marker, output.getvalue())
            self.assertNotIn("private-secret-prose", output.getvalue())
            context=json.loads(output.getvalue().splitlines()[0].split(" ",1)[1])
            self.assertTrue(output.getvalue().startswith("IRONLEAF_NATIVE_LOADER_CONTEXT_V1 "))
            self.assertEqual(context,{"stem":"fixture-0","domain":row["domain"],"case":row["case"],
                "identity":execution["identity"],"image":image,"libraries":provider["libraries"],
                "provider_sha256":hashlib.sha256(canonical(provider).encode()).hexdigest()})
            self.assertEqual(errors.getvalue(),'IRONLEAF_NATIVE_LOADER_REJECT_V1 {"reason":"unsupported_grammar","stem":"fixture-0"}\n')

    def test_valid_loader_uses_identical_emitted_and_parsed_bytes(self):
        raw=loader_sample(); row,execution,image,provider=self.context_facts()
        with self.modeled_loader(raw) as (base,directory,path):
            # Keep real file guards; Windows mode modeling is explicit above.
            original_snapshot=native.snapshot
            def snapshot(*args,**kwargs):
                value=original_snapshot(*args,**kwargs)
                if os.name=="nt":value["mode"]=0o100600
                return value
            original_read=native.sealed_loader_bytes
            def read(path,base,sealed):
                actual=dict(sealed)
                if os.name=="nt":actual["mode"]=os.stat(path).st_mode
                return original_read(path,base,actual)
            output=io.StringIO()
            with mock.patch.object(native,"snapshot",side_effect=snapshot), mock.patch.object(native,"sealed_loader_bytes",side_effect=read), mock.patch.object(native,"parse_loader_evidence",wraps=parse_loader_evidence) as parser, mock.patch.object(native,"emit_raw",wraps=native.emit_raw) as emitted, contextlib.redirect_stdout(output):
                sealed,evidence=native.retain_loader_evidence(directory,execution,row,image,provider,base,"fixture-0")
            streams,records=native_records(output.getvalue().encode())
            self.assertEqual(streams[("fixture-0","loader")], raw)
            self.assertIs(parser.call_args.args[0], emitted.call_args.args[2])
            self.assertEqual(parser.call_args.args[0], raw)
            self.assertEqual(sealed["sha256"],hashlib.sha256(raw).hexdigest())
            self.assertEqual(evidence,parse_loader_evidence(raw,42,image["path"],provider))
            self.assertEqual(records,[])

    def test_loader_custody_refuses_before_transport_and_diagnostic_is_static(self):
        row,execution,image,provider=self.context_facts()
        for change in ("extra_pid", "changed", "public_mode", "empty"):
            with self.modeled_loader(loader_sample()) as (base,directory,path):
                sealed={"mode":0o100600,"size":1}
                if change=="extra_pid":(directory/"trace.43").write_bytes(b"extra")
                if change=="public_mode":sealed["mode"]=0o100644
                if change=="empty":sealed["size"]=0
                changed=dict(sealed,size=2) if change=="changed" else sealed
                with mock.patch.object(native,"snapshot",side_effect=[sealed,changed]), mock.patch.object(native,"sealed_loader_bytes",return_value=b"x"), mock.patch.object(native,"emit_raw") as emitted, mock.patch.object(native,"parse_loader_evidence") as parser:
                    with self.assertRaises(ValueError):
                        native.retain_loader_evidence(directory,execution,row,image,provider,base,"fixture-0")
                    emitted.assert_not_called();parser.assert_not_called()
        # Exercise the existing top-level exception boundary with untrusted
        # exception prose: only a static class name, never its text, is printed.
        tree=ast.parse((HERE/"native_adapter.py").read_text())
        guard=next(n for n in tree.body if isinstance(n,ast.If) and isinstance(n.test,ast.Compare) and isinstance(n.test.left,ast.Name) and n.test.left.id=="__name__")
        stderr=io.StringIO()
        def reject():raise InvalidLog("/private/secret untrusted exception prose")
        namespace={"__name__":"__main__","main":reject,"sys":SimpleNamespace(stderr=stderr),"canonical":canonical}
        with self.assertRaises(SystemExit):exec(compile(ast.Module(body=[guard],type_ignores=[]),"static-failure-boundary","exec"),namespace)
        self.assertEqual(stderr.getvalue(),'IRONLEAF_NATIVE_FAILURE_V1 {"class":"InvalidLog"}\n')

    def test_static_loader_rejection_codes_and_bounded_context(self):
        # Census comes from unchanged parser constants, never arbitrary prose.
        parser_tree=ast.parse((HERE/"log_acceptance.py").read_text())
        parser=next(n for n in parser_tree.body if isinstance(n,ast.FunctionDef) and n.name=="parse_loader_evidence")
        messages={n.exc.args[0].value for n in ast.walk(parser) if isinstance(n,ast.Raise) and isinstance(n.exc,ast.Call) and isinstance(n.exc.func,ast.Name) and n.exc.func.id=="InvalidLog" and isinstance(n.exc.args[0],ast.Constant)}
        self.assertEqual(set(native.LOADER_REJECT_CODES),messages)
        row,execution,image,provider=self.context_facts()
        for message in sorted(messages)+["/private/secret arbitrary exception prose"]:
            error=InvalidLog(message); output=io.StringIO(); errors=io.StringIO()
            with self.modeled_loader(b"x\n") as (base,directory,path), mock.patch.object(native,"snapshot",return_value={"mode":0o100600,"size":2}), mock.patch.object(native,"sealed_loader_bytes",return_value=b"x\n"), mock.patch.object(native,"parse_loader_evidence",side_effect=error), contextlib.redirect_stdout(output), contextlib.redirect_stderr(errors):
                with self.assertRaises(InvalidLog) as caught:
                    native.retain_loader_evidence(directory,execution,row,image,provider,base,"fixture-0")
                self.assertIs(caught.exception,error)
            reason=json.loads(errors.getvalue().split(" ",1)[1])
            self.assertEqual(reason,{"stem":"fixture-0","reason":native.LOADER_REJECT_CODES.get(message,"unknown")})
            self.assertNotIn(message,errors.getvalue())
            self.assertNotIn("private/secret",output.getvalue()+errors.getvalue())
            self.assertLessEqual(len(errors.getvalue()),160)
        output=io.StringIO()
        with contextlib.redirect_stdout(output),self.assertRaisesRegex(ValueError,"loader context cap"):
            native.emit_loader_context("fixture-0",row,execution,dict(image,path="x"*5000),provider)
        self.assertEqual(output.getvalue(),"")

    def test_bounded_loader_descriptor_guards_and_close(self):
        info=SimpleNamespace(st_mode=0o100600,st_size=4,st_dev=1,st_ino=2,st_mtime_ns=3,st_ctime_ns=4)
        sealed={"path":"safe-leaf","dev":1,"ino":2,"size":4,"mtime_ns":3,"ctime_ns":4,"mode":0o100600,"sha256":hashlib.sha256(b"data").hexdigest()}
        model=SealDiagnosticTests().descriptor_model
        changed=SimpleNamespace(**dict(vars(info),st_ctime_ns=9));replaced=SimpleNamespace(**dict(vars(info),st_ino=9))
        for first,chunks,last,path_info,changed_hash in (
            (info,(b"data",b""),info,info,False),
            (SimpleNamespace(**dict(vars(info),st_mode=0o120777)),(),info,info,False),
            (SimpleNamespace(**dict(vars(info),st_size=5)),(),info,info,False),
            (info,(b"data!",),info,info,False),
            (info,(b"data",b""),changed,info,False),
            (info,(b"data",b""),info,replaced,False),
            (info,(b"data",b""),info,info,True)):
            expected=dict(sealed)
            if changed_hash:expected["sha256"]="0"*64
            valid=first is info and last is info and path_info is info and not changed_hash and chunks==(b"data",b"")
            with mock.patch.object(native,"MIB",4),model(first,chunks,last,path_info) as (opened,read,closed):
                if valid:self.assertEqual(native.sealed_loader_bytes("safe-leaf",".",expected),b"data")
                else:
                    with self.assertRaises(ValueError):native.sealed_loader_bytes("safe-leaf",".",expected)
                closed.assert_called_once_with(91)
                self.assertEqual(opened.call_args.args[1],os.O_RDONLY|os.O_NOFOLLOW|os.O_NONBLOCK)
                self.assertTrue(all(call.args[1]<=4 for call in read.call_args_list))
                if not chunks:read.assert_not_called()


class NativeDomainTests(unittest.TestCase):
    def modeled_evidence(self, entry=False):
        """Canned JSON/libtest/loader bytes only; no executable exists or runs."""
        row = native.cases_manifest()["entry"] if entry else native.cases_manifest()["cases"][-2]
        base = Path("/owned"); source = Path("/source")
        image = {"path": str(base / "target" / ("release/"+row["bin"] if entry else "debug/deps/"+row["exe"]+"-abcdef")), "sha256": "e"*64}
        objects = {"provider": provider_sample(), "row": row, "source_root": source, "base": base, "image": image}
        streams = {}
        def run(stem, argv, out, err=b"", pid=42):
            streams[(stem, "stdout")] = out; streams[(stem, "stderr")] = err
            return {"stem": stem, "argv": argv, "identity": {"pid": pid, "start": pid, "ppid": 7, "group": 7, "session": 7}, "exit": 0, "reader_eof": {"stdout": True, "stderr": True}, "logs": {k: {"size": len(v), "sha256": hashlib.sha256(v).hexdigest()} for k,v in (("stdout",out),("stderr",err))}}
        cargo = str(base / "rustup/toolchains/1.99.0-x86_64-unknown-linux-gnu/bin/cargo")
        argv = [cargo, "build" if entry else "test", "--manifest-path", str(source/row["manifest"]), "-p", row["package"]] + (["--bin", row["bin"]] if entry else ["--lib"]) + ["--features", row["feature"]] + (["--release"] if entry else []) + ["--locked","--offline","-j1"] + ([] if entry else ["--no-run"]) + ["--message-format=json"]
        artifact = {"reason":"compiler-artifact","manifest_path":str(source/row["artifact_manifest"]),"target":{"name":row["bin"] if entry else row["exe"],"kind":["bin"] if entry else ["lib"]},"features":row["artifact_features"],"profile":{"test":not entry},"executable":image["path"]}
        built = run("build", argv, (json.dumps(artifact)+'\n{"reason":"build-finished","success":true}\n').encode())
        if entry:
            inspected = run("elf", ["/usr/bin/readelf", "--wide", "--file-header", "--program-headers", "--dynamic", image["path"]], b"ELF64 X86-64 [Requesting program interpreter: /lib64/ld-linux-x86-64.so.2]\n")
            records = [("IRONLEAF_NATIVE_ENTRY_V1", {"source":EXPECTED_SOURCE,"tree":EXPECTED_TREE,"image":image,"build":built,"elf":{"raw":inspected,"needed":[]},"launched":False})]
        else:
            name = row["case"]
            listed = run("list", [image["path"],name,"--exact","--list"], (name+": test\n\n1 test, 0 benchmarks\n").encode(), pid=41)
            executed = run("run", [image["path"],name,"--exact","--test-threads=1"], ("running 1 test\ntest "+name+" ... ok\ntest result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 2 filtered out; finished in 0.01s\n").encode())
            loader = loader_sample(image=image["path"]); streams[("run","loader")] = loader
            case = {"domain":"fixture","case":name,"evidence_class":row["evidence_class"],"image":image,"execution":executed,"discovery":listed,"run_ignored":False,"passed":1,"loader":{"stream_stem":"run","raw":{"path":"/owned/evidence/loader-fixture/trace.42","size":len(loader),"sha256":hashlib.sha256(loader).hexdigest(),"mode":0o100600},"evidence":parse_loader_evidence(loader,42,image["path"],objects["provider"])}}
            summary = {"domain":"fixture","source":EXPECTED_SOURCE,"tree":EXPECTED_TREE,"passed":1,"provider_sha256":hashlib.sha256(canonical(objects["provider"]).encode()).hexdigest(),"test_elf_sha256":image["sha256"],"build":built}
            records = [("IRONLEAF_NATIVE_CASE_V1",case),("IRONLEAF_NATIVE_DOMAIN_V1",summary)]
        objects.update(streams=streams,records=records)
        return objects

    def render_modeled(self, obj):
        out = io.StringIO()
        with contextlib.redirect_stdout(out):
            for (stem, channel), raw in obj["streams"].items(): native.emit_raw(stem,channel,raw)
            for kind,value in obj["records"]: print(kind+" "+canonical(value))
        return out.getvalue().encode()

    def test_manifest_matrix_and_exact_ignored_scope(self):
        value = native.cases_manifest()
        self.assertEqual([sum(r["domain"] == name for r in value["cases"]) for name in ("components", "fixture", "workload")], [15, 1, 1])
        self.assertEqual(sum(r["run_ignored"] for r in value["cases"]), 1)
        self.assertIs(value["entry"]["launch"], False)
        for mutate in (lambda j: j["cases"].pop(),
                       lambda j: j["cases"][0].update(run_ignored=True),
                       lambda j: j["cases"][0].update(feature="railway-playtest"),
                       lambda j: j["cases"][0].update(manifest="../Cargo.toml"),
                       lambda j: j["entry"].update(launch=True)):
            changed = copy.deepcopy(value); mutate(changed)
            with mock.patch.object(Path, "read_bytes", return_value=json.dumps(changed).encode()):
                with self.assertRaises(ValueError): native.cases_manifest()

    def test_loader_phnum_ascii_padding_preserves_mapping_guards(self):
        raw=loader_sample(); metadata=b"entry: 0x00  phdr: 0x02  phnum: 10"
        expected=parse_loader_evidence(raw,42,"/owned/test-elf",provider_sample())
        for count in (1,2,17):
            padded=metadata.replace(b"phnum: 10",b"phnum:"+b" "*count+b"10")
            self.assertEqual(parse_loader_evidence(raw.replace(metadata,padded),42,"/owned/test-elf",provider_sample()),expected)
        for field in (b"phnum:10",b"phnum: +10",b"phnum: -10",b"phnum: 0xa",
                      b"phnum: ",b"phnum:\t10",b"phnum: \t10",b"phnum: \xc2\xa010",b"phnum: 10 extra"):
            malformed=metadata.replace(b"phnum: 10",field)
            with self.subTest(field=field),self.assertRaises((InvalidLog,UnicodeError)):
                parse_loader_evidence(raw.replace(metadata,malformed),42,"/owned/test-elf",provider_sample())
        metadata_only=b" 42:\t"+metadata.replace(b"phnum: 10",b"phnum:                 11")+b"\n"
        with self.assertRaisesRegex(InvalidLog,"loader map/init/fini or program completion missing"):
            parse_loader_evidence(metadata_only,42,"/owned/test-elf",provider_sample())

    def test_loader_pid_path_init_and_unknown_grammar_refuse(self):
        raw = loader_sample(); provider = provider_sample()
        result = parse_loader_evidence(raw, 42, "/owned/test-elf", provider)
        self.assertEqual(result["mapped_objects"], ["libcrypto"])
        self.assertIn("not /proc", result["classification"])
        for bad in (raw.replace(b"42:", b"41:"), raw[:-1],
                    raw.replace(b"file=libcrypto.so.3 [0]; generating link map\n", b"trying file=/owned/openssl/lib/libcrypto.so.3\n"),
                    raw.replace(b"calling init: /owned/openssl/lib/libcrypto.so.3", b"calling init: /usr/lib/x86_64-linux-gnu/libcrypto.so.3"),
                    raw.replace(b"calling init: /owned/openssl/lib/libcrypto.so.3", b"calling init: /owned/openssl/lib/libcrypto.so"),
                    raw.replace(b"calling init: /owned/openssl/lib/libcrypto.so.3", b"calling init: /owned/openssl/lib/libcrypto.so.3 (deleted)"),
                    raw.replace(b"initialize program: /owned/test-elf", b"initialize program: /owned/wrong-elf"),
                    raw.replace(b"calling fini: /owned/openssl/lib/libcrypto.so.3 [0]", b"trying file=/owned/openssl/lib/libcrypto.so.3"),
                    raw + b" 42:\tfile=/tmp/unqualified-provider.so [0]; generating link map\n",
                    raw + b" 42:\tunknown loader grammar\n",
                    raw + b" 42:\tfile=libcrypto.so.3 [0]; generating link map\n"):
            with self.subTest(bad=bad[-90:]), self.assertRaises(ValueError):
                parse_loader_evidence(bad, 42, "/owned/test-elf", provider)

    def test_dedicated_transport_cannot_be_forged_by_child_text(self):
        payload = b'IRONLEAF_NATIVE_CASE_V1 {"passed":1}\nnot a loader diagnostic\n'
        stream = io.StringIO()
        with contextlib.redirect_stdout(stream): native.emit_raw("fixture-0-run", "stdout", payload)
        raw = stream.getvalue().encode(); streams, records = native_records(raw)
        self.assertEqual(streams[("fixture-0-run", "stdout")], payload)
        self.assertEqual(records, [])
        for bad in (raw[:raw.rfind(b"IRONLEAF_NATIVE_RAW_END_V1")],
                    raw.replace(b'"index":0', b'"index":1'),
                    raw.replace(hashlib.sha256(payload).hexdigest().encode(), b"f" * 64, 1),
                    raw + raw):
            with self.assertRaises(ValueError): native_records(bad)

    def test_exact_native_list_and_run_reject_zero_extra_and_ignored(self):
        name = "ffi::tests::case"
        listed = (name + ": test\n\n1 test, 0 benchmarks\n").encode()
        accept_native_list(listed, name)
        good = ("running 1 test\ntest " + name + " ... ok\ntest result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 12 filtered out; finished in 0.01s\n").encode()
        self.assertEqual(accept_native_execution(good, name), 1)
        for raw in (good[:-1], good.replace(b"running 1", b"running 0"), good.replace(b" ... ok", b" ... ignored"), good.replace(b"1 passed", b"0 passed"), good + good):
            with self.assertRaises(ValueError): accept_native_execution(raw, name)
        with self.assertRaises(ValueError): accept_native_list(listed + listed, name)

    def test_cargo_manifest_features_and_artifact_are_exact(self):
        row = native.cases_manifest()["cases"][-2]
        with tempfile.TemporaryDirectory() as tmp:
            base = Path(tmp); source = base / "source"; target = base / "target/debug/deps"; target.mkdir(parents=True)
            image = target / (row["exe"] + "-abcdef")
            header = bytearray(20); header[:6] = b"\x7fELF\x02\x01"; header[18:20] = b"\x3e\x00"; image.write_bytes(header)
            obj = {"reason": "compiler-artifact", "manifest_path": str(source / row["artifact_manifest"]), "target": {"name": row["exe"], "kind": ["lib"]}, "features": row["artifact_features"], "profile": {"test": True}, "executable": str(image)}
            def encode(value): return (json.dumps(value) + '\n{"reason":"build-finished","success":true}\n').encode()
            # Windows models file metadata only. Linux no-follow custody is
            # independently required by native_main and POSIX mock gates.
            with mock.patch.object(os, "O_NOFOLLOW", getattr(os, "O_NOFOLLOW", 0), create=True), mock.patch.object(os, "O_NONBLOCK", getattr(os, "O_NONBLOCK", 0), create=True):
                result = native.artifact_from_cargo(encode(obj), source, base, row)
                self.assertEqual(result["sha256"], hashlib.sha256(header).hexdigest())
                for field, value in (("manifest_path", str(source / "wrong/Cargo.toml")), ("features", ["native"]), ("profile", {"test": False}), ("target", {"name": row["exe"], "kind": ["bin"]}), ("executable", str(base / image.name))):
                    bad = dict(obj); bad[field] = value
                    with self.subTest(field=field), self.assertRaises(ValueError): native.artifact_from_cargo(encode(bad), source, base, row)
                duplicate = (json.dumps(obj) + "\n").encode() + encode(obj)
                with self.assertRaises(ValueError): native.artifact_from_cargo(duplicate, source, base, row)

    def test_native_domain_requires_dedicated_loader_and_exact_process(self):
        obj = self.modeled_evidence()
        def check(value): return accept_native_domain(self.render_modeled(value),[value["row"]],value["provider"],EXPECTED_SOURCE,EXPECTED_TREE,value["source_root"],value["base"])
        self.assertEqual(check(obj)["passed"],1)
        for change in (lambda j:j["streams"].pop(("run","loader")),
                       lambda j:j["records"][0][1]["execution"]["identity"].update(pid=43),
                       lambda j:j["records"][0][1]["execution"]["argv"].append("--ignored"),
                       lambda j:j["records"][0][1]["loader"]["raw"].update(mode=0o100644),
                       lambda j:j["records"][0][1]["discovery"]["reader_eof"].update(stderr=False),
                       lambda j:j["records"][1][1].update(provider_sha256="f"*64)):
            bad=copy.deepcopy(obj);change(bad)
            with self.assertRaises(ValueError):check(bad)

    def test_entry_is_compile_link_inspection_only(self):
        obj=self.modeled_evidence(entry=True)
        def check(value):return accept_native_entry(self.render_modeled(value),value["row"],EXPECTED_SOURCE,value["base"],EXPECTED_TREE,value["source_root"])
        self.assertIs(check(obj)["launched"],False)
        for change in (lambda j:j["records"][0][1].update(launched=True),
                       lambda j:j["records"][0][1]["elf"]["raw"]["argv"].__setitem__(0,j["image"]["path"]),
                       lambda j:j["records"][0][1]["build"]["argv"].remove("--release")):
            bad=copy.deepcopy(obj);change(bad)
            with self.assertRaises(ValueError):check(bad)

    def test_sealed_file_replacement_and_provider_drift_refuse(self):
        with tempfile.TemporaryDirectory() as tmp:
            base = Path(tmp); (base / "evidence").mkdir(); file = base / "library"; file.write_bytes(b"original")
            with mock.patch.object(os, "O_NOFOLLOW", getattr(os, "O_NOFOLLOW", 0), create=True), mock.patch.object(os, "O_NONBLOCK", getattr(os, "O_NONBLOCK", 0), create=True):
                before = native.snapshot(file, base); file.write_bytes(b"changed!")
                try: changed = native.snapshot(file, base)
                except ValueError: pass  # Refusal is also the correct changed-file outcome.
                else: self.assertNotEqual(changed, before)
                value = provider_sample()
                with mock.patch.object(native, "provider_snapshot", return_value=value), mock.patch.object(native, "snapshot", return_value={"modeled_metadata": True}):
                    native.seal_provider(base); self.assertEqual(native.check_provider(base), value)
                with mock.patch.object(native, "provider_snapshot", return_value={"changed": True}), mock.patch.object(native, "snapshot", return_value={"modeled_metadata": True}):
                    with self.assertRaises(ValueError): native.check_provider(base)
                with mock.patch.object(native.os, "lstat", return_value=SimpleNamespace(st_mode=0o120777)):
                    with self.assertRaises(ValueError): native.no_link_parents(file, base)

    def test_provider_archive_alias_and_version_cannot_be_header_only(self):
        with tempfile.TemporaryDirectory() as tmp:
            base=Path(tmp);tool=base/"modeled-compiler";tool.write_bytes(b"not an executable")
            link=SimpleNamespace(st_mode=0o120777,st_dev=1,st_ino=2,st_mtime_ns=3,st_ctime_ns=4)
            original_lstat=os.lstat
            def lstat(path,*args,**kwargs):
                return link if str(path).endswith(("libcrypto.so","libssl.so")) else original_lstat(path,*args,**kwargs)
            def sealed(path,*args,**kwargs):
                return {"path":str(path),"sha256":native.ARCHIVE_SHA if str(path).endswith(".tar.gz") else "a"*64}
            def target(path):return Path(path).name+".3"
            with mock.patch.object(native,"snapshot",side_effect=sealed),mock.patch.object(native.os,"lstat",side_effect=lstat),mock.patch.object(native.os,"readlink",side_effect=target),mock.patch.object(native.shutil,"which",return_value=str(tool)),mock.patch.object(Path,"read_bytes",return_value=b"OpenSSL 3.5.9 header model"):
                self.assertEqual(native.provider_snapshot(base)["archive"]["sha256"],native.ARCHIVE_SHA)
                with mock.patch.object(native.os,"readlink",return_value="../../unqualified.so"):
                    with self.assertRaises(ValueError):native.provider_snapshot(base)
                with mock.patch.object(Path,"read_bytes",return_value=b"OpenSSL 3.0 header"):
                    with self.assertRaises(ValueError):native.provider_snapshot(base)
                with mock.patch.object(native,"snapshot",side_effect=lambda path,*args,**kwargs:dict(sealed(path),sha256="b"*64)):
                    with self.assertRaises(ValueError):native.provider_snapshot(base)

    def test_native_profile_cannot_accept_default_receipt(self):
        def phase(label):
            return {"label": label, "exit": 0, "stop_confirmed": True, "reader_eof": {"stdout": True, "stderr": True}, "readers_closed": True, "outputs_closed": True}
        def record(phases):
            return {"status": "PASS", "source": EXPECTED_SOURCE, "tree": EXPECTED_TREE, "source_before_sha256": "c" * 64, "source_after_sha256": "c" * 64, "source_before_count": 1514, "source_after_count": 1514, "source_bookend_passed": True, "events": [phase(s) for s in phases]}
        old = encode_settlement(record(EXPECTED_PHASES), "d" * 64, True)
        self.assertEqual(parse_settlement(old)["status"], "PASS")
        self.assertEqual(parse_native_settlement(old)["status"], "UNKNOWN")
        new = encode_settlement(record(NATIVE_PHASES), "d" * 64, True)
        self.assertEqual(parse_native_settlement(new)["status"], "PASS")
        self.assertEqual(parse_settlement(new)["status"], "UNKNOWN")
        self.assertEqual(parse_native_settlement(encode_settlement(record(NATIVE_PHASES[:-1]), "d" * 64, True))["status"], "UNKNOWN")
        self.assertEqual(sum(NATIVE_SECONDS), 2160)
        self.assertEqual(NATIVE_PHASES[-1], "strict-native-feature-clippy")

    @unittest.skipUnless(sys.platform == "linux" and hasattr(os, "pidfd_open") and hasattr(os, "waitid"), "native nested Python model requires Linux pidfd/session APIs")
    def test_nested_python_child_records_identity_exit_and_pipe_closure(self):
        with tempfile.TemporaryDirectory() as tmp:
            base=Path(tmp);(base/"evidence").mkdir()
            out=io.StringIO()
            with contextlib.redirect_stdout(out),mock.patch.object(sys,"stderr",SimpleNamespace(buffer=io.BytesIO())):
                raw,record=native.capture([sys.executable,"-I","-S","-B","-c","print('bounded Python model')"],dict(os.environ),base,"python-model",5)
                self.assertEqual(raw["stdout"],b"bounded Python model\n")
                self.assertEqual(record["reader_eof"],{"stdout":True,"stderr":True})
                self.assertEqual(record["exit"],0)
                self.assertGreater(record["identity"]["start"],0)
                with self.assertRaises(ValueError):
                    native.capture([sys.executable,"-I","-S","-B","-c","raise SystemExit(7)"],dict(os.environ),base,"python-model-failure",5)

    def test_native_orchestration_preserves_domains_before_final_strict_failure(self):
        from test_storage_settlement_mock import OsProxy, SettlementRegression
        tree = ast.parse((HERE / "qualify_nativefrontend26a5520.py").read_text())
        wanted = {"require", "error_details", "emit_result", "sanitize_build_environment", "native_main"}
        selected = [n for n in tree.body if isinstance(n, ast.FunctionDef) and n.name in wanted]
        self.assertEqual({n.name for n in selected}, wanted)
        with tempfile.TemporaryDirectory() as tmp:
            directory = Path(tmp); source = directory / "source"; runner = directory / "runner"; source.mkdir(); runner.mkdir()
            env = dict(os.environ); events = []; commands = []; provider = {"mock": "not a native library"}
            proxy = OsProxy(dict(os.environ, SOURCE_DIR=str(source), RUNNER_TEMP=str(runner)))
            proxy.O_NOFOLLOW=0;proxy.O_NONBLOCK=0
            namespace = {"__file__": str(HERE / "qualify_nativefrontend26a5520.py"), "os": proxy, "sys": SimpleNamespace(platform="linux", executable=sys.executable), "signal": SimpleNamespace(SIGCHLD=1, SIG_IGN=2, getsignal=lambda _: 0, pidfd_send_signal=lambda *args: None), "ctypes": SimpleNamespace(CDLL=lambda _: SimpleNamespace(prctl=lambda *args: 0)), "Path": Path, "time": time, "json": json, "hashlib": hashlib, "shutil": SimpleNamespace(which=lambda _: "synthetic-rustup"), "canonical": canonical, "encode_settlement": encode_settlement, "inventory_digest": lambda _: "c" * 64, "COMMIT": EXPECTED_SOURCE, "TREE": EXPECTED_TREE, "START": time.monotonic(), "MIB": 1024**2, "ENV": env, "events": events, "console_bytes": 0, "phase": "init", "result_emitted": False, "qualification_passed": False, "NATIVE_PHASES": NATIVE_PHASES, "NATIVE_SECONDS": NATIVE_SECONDS, "bookend": lambda: {"synthetic": "c" * 40}, "sample": lambda: None, "check_mock_evidence": lambda *args, **kw: None, "phase_bytes": lambda *args: b"synthetic", "accept_native_entry": lambda *args: {"launched": False}}
            def accept_domain(raw, rows, *args):
                number = {"components": 101, "fixture": 102, "workload": 103}[rows[0]["domain"]]
                return {"domain": rows[0]["domain"], "passed": len(rows), "processes": [(number, number)]}
            namespace["accept_native_domain"] = accept_domain
            def run(label, argv, seconds, cwd=None, absolute_deadline=None):
                commands.append((label, argv, env.get("RUSTFLAGS")))
                item = SettlementRegression.phase(label, 23 if label == NATIVE_PHASES[-1] else 0); events.append(item)
                if label == NATIVE_PHASES[-1]:
                    item["primary_failure"] = {"type": "RuntimeError"}; namespace["phase"] = label + ":running"
                    raise RuntimeError("known-source strict warning domain failed")
            namespace["run"] = run
            exec(compile(ast.Module(body=selected, type_ignores=[]), "synthetic-native-main", "exec"), namespace)
            with mock.patch.object(native, "seal_provider", return_value=provider), mock.patch.object(native, "check_provider", return_value=provider), mock.patch.object(native, "emit_raw"), contextlib.redirect_stdout(io.StringIO()), self.assertRaisesRegex(RuntimeError, "strict warning"):
                namespace["native_main"]()
            self.assertEqual([r[0] for r in commands], list(NATIVE_PHASES))
            by_label = {r[0]: r for r in commands}
            for label in ("native-component-tests", "native-fixed-fixture", "native-fixed-workload", "entry-native-release-build"):
                self.assertNotIn("-Dwarnings", by_label[label][2])
                self.assertIn("-rpath", by_label[label][2])
                argv = by_label[label][1]; self.assertEqual(argv[1:4], ["-I", "-S", "-B"])
            argv = by_label["strict-native-feature-clippy"][1]
            self.assertEqual(argv[-3:], ["--", "-D", "warnings"])
            self.assertIn("--lib", argv); self.assertIn("--tests", argv)
            self.assertEqual(argv[argv.index("--features")+1], "native-http")
            self.assertNotIn("--all-features", argv)
            saved = json.loads((namespace["BASE"] / "evidence/result.json").read_text())
            self.assertEqual(saved["status"], "FAIL")
            self.assertEqual(len(saved["native_results"]), 4)
            self.assertFalse(namespace["qualification_passed"])
            receipt = parse_native_settlement(encode_settlement(saved, "d" * 64, True))
            self.assertEqual(receipt["status"], "FAIL")
            self.assertEqual(receipt["phases"][-1]["exit"], 23)
