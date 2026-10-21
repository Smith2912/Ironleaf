"""V2 pure actual-parser/envelope models; no probe imports, main or OS collection."""
import ast
import hashlib
import io
import json
from pathlib import Path
import posixpath
import re
import stat
import sys
from types import SimpleNamespace
import unittest

SOURCE=Path(__file__).resolve().parent.parent/'REF_EXECUTOR_METADATA_PROBE_V3-20261021/probe_executor_metadata.py'
EXPECTED='5558fde347cfe57e4bf993886deb3c618afce730f89a0bed115f885d2aa41755'
CONSTANTS={'MAX_ENTRIES','MAX_DEPTH','MAX_READ','MAX_REPORT','REPORT_ENVELOPE_RESERVE',
 'WORK_SECONDS','TOTAL_SECONDS','CHUNK','JDK_PREFIXES','DOCKER_CANDIDATES','DOCKER_EXCLUDED_ALIASES', 'OS_CANDIDATES',
 'PACKAGE_STATUS','PACKAGE_NAMES','RELEASE_KEYS','OS_KEYS','ENV_KEYS','SAFE_PATH'}

def load():
    raw=SOURCE.read_bytes()
    assert len(raw)<=32768 and hashlib.sha256(raw).hexdigest()==EXPECTED
    tree=ast.parse(raw)
    nodes=[n for n in tree.body if
      (isinstance(n,ast.Assign) and all(isinstance(t,ast.Name) and t.id in CONSTANTS for t in n.targets)) or
      (isinstance(n,ast.ClassDef) and n.name in ['Collector','StopCollection']) or
      (isinstance(n,ast.FunctionDef) and n.name in ['report_line','bounded_report'])]
    ns=dict(os=SimpleNamespace(geteuid=lambda:1000,path=posixpath),
      time=SimpleNamespace(monotonic=lambda:100.0),hashlib=hashlib,json=json,re=re,stat=stat)
    exec(compile(ast.Module(body=nodes,type_ignores=[]),'pinned-pure-envelope-guards','exec'),ns)
    assert 'main' not in ns
    # Verify main's omission branch requires a non-success exit, without executing main.
    main=next(n for n in tree.body if isinstance(n,ast.FunctionDef) and n.name=='main')
    branch=next(n for n in main.body if isinstance(n,ast.If) and
      isinstance(n.test,ast.Name) and n.test.id=='selected_metadata_omitted')
    assert len(branch.body)==1 and isinstance(branch.body[0],ast.Assign)
    assert branch.body[0].targets[0].id=='exit_code' and branch.body[0].value.value==2
    return ns

def report():
    return dict(schema='ironleaf-installed-executor-metadata-v1',status='collected_not_runtime_qualified',
      runtime_admitted=False,provenance_attested=False,reference_attempt_started=False,
      limits=dict(JSON_stdout_bytes=1048576),entries_debited=7,file_body_bytes_read=16,
      elapsed_monotonic_seconds=1.0,jdk_release_selected_fields={'JAVA_VERSION':'25'},
      os_release_selected_fields={},selected_package_metadata=[])

class EnvelopeModels(unittest.TestCase):
    def setUp(self): self.ns=load()
    def test_original_exact_parser_counterexample_has_truthful_bounded_fallback(self):
        ns=self.ns; c=ns['Collector']()
        jdk=b'\n'.join(k.encode()+b'='+b'\0'*1024 for k in sorted(ns['RELEASE_KEYS']))
        osdata=b'\n'.join(k.encode()+b'='+b'\0'*1024 for k in sorted(ns['OS_KEYS']))
        packages=b'\n\n'.join(b'Package: '+name.encode()+b'\n'+b'\n'.join(
          k+b': '+b'\0'*512 for k in [b'Version',b'Architecture',b'Status',b'Source'])
          for name in sorted(ns['PACKAGE_NAMES']))
        self.assertEqual(len(jdk)+len(osdata)+len(packages),28328)
        c.fixed_file=lambda *_:packages; c.package_metadata()
        fields=dict(jdk_release_selected_fields=c.selected_fields(jdk,ns['RELEASE_KEYS']),
          os_release_selected_fields=c.selected_fields(osdata,ns['OS_KEYS']),selected_package_metadata=c.packages)
        size=len(json.dumps(fields,sort_keys=True,separators=(',',':'),ensure_ascii=True).encode())
        self.assertEqual(size,166838)
        r=report(); r.update(fields); prior={'class':'StopCollection','reason':'synthetic_prior'}; r['failure']=prior
        for i in range(3): c.add({'kind':'tiny','index':i,'data':'\0\U0001f600'})
        raw,omitted=ns['bounded_report'](r,c.rows,c.row_bytes); parsed=json.loads(raw)
        self.assertTrue(omitted); self.assertLessEqual(len(raw),1048576)
        self.assertEqual(parsed['status'],'incomplete_selected_metadata_envelope_budget')
        self.assertTrue(parsed['selected_metadata_omitted'])
        self.assertEqual(parsed['collection_failure'],prior)
        self.assertEqual(parsed['observations'],c.rows)
        self.assertEqual(parsed['row_bytes_debited'],c.row_bytes)
        for key in fields:
            self.assertIn(key,parsed['omitted_fields']); self.assertNotIn(key,parsed)
        for key in ['entries_debited','file_body_bytes_read','elapsed_monotonic_seconds']:
            self.assertEqual(parsed[key],r[key])
        for key in ['runtime_admitted','provenance_attested','reference_attempt_started']:
            self.assertIs(parsed[key],False)
    def test_ordinary_selected_fields_preserved_without_qualification(self):
        r=report(); raw,omitted=self.ns['bounded_report'](r,[],0)
        self.assertFalse(omitted); self.assertEqual(json.loads(raw),dict(r,observations=[]))
    def test_actual_escaped_envelope_exact_boundary_and_one_byte_above(self):
        ns=self.ns
        for target in [65536,65537]:
            r=report(); base=len(ns['report_line'](dict(r,observations=[])))
            extra=target-base; zeros,tail=divmod(extra,6)
            r['jdk_release_selected_fields']['JAVA_VERSION']='25'+'\0'*zeros+'x'*tail
            self.assertLessEqual(zeros+tail+2,65536)
            self.assertEqual(len(ns['report_line'](dict(r,observations=[]))),target)
            raw,omitted=ns['bounded_report'](r,[],0)
            self.assertEqual(omitted,target>65536)
            self.assertLessEqual(len(raw),65536)
    def test_scaled_actual_row_budget_and_exact_array_accounting(self):
        ns=self.ns; ns['MAX_REPORT']=4096; ns['REPORT_ENVELOPE_RESERVE']=1024
        c=ns['Collector']()
        while True:
            try:c.add({'kind':'tiny','data':'x'*127})
            except ns['StopCollection']:break
        self.assertLessEqual(c.row_bytes,3072)
        r=report(); raw,omitted=ns['bounded_report'](r,c.rows,c.row_bytes)
        self.assertFalse(omitted); self.assertLessEqual(len(raw),4096)
        e=len(ns['report_line'](dict(r,observations=[])))
        self.assertEqual(len(raw),e+c.row_bytes-1)
    def test_row_ledger_over_original_cap_fails_closed(self):
        with self.assertRaises(SystemExit) as caught:
            self.ns['bounded_report'](report(),[],983041)
        self.assertEqual(caught.exception.code,124)
    def test_even_oversize_fallback_prior_failure_fails_closed(self):
        r=report(); r['failure']={'reason':'\0'*12000}
        with self.assertRaises(SystemExit) as caught:self.ns['bounded_report'](r,[],0)
        self.assertEqual(caught.exception.code,124)
    def test_actual_final_size_guard_rejects_false_ledger(self):
        ns=self.ns; ns['MAX_REPORT']=4096; ns['REPORT_ENVELOPE_RESERVE']=1024
        with self.assertRaises(SystemExit) as caught:
            ns['bounded_report'](report(),[{'data':'x'*5000}],0)
        self.assertEqual(caught.exception.code,124)

def main():
    global SOURCE
    if len(sys.argv)==3 and sys.argv[1]=='--probe-source':SOURCE=Path(sys.argv[2])
    elif len(sys.argv)!=1:return 2
    suite=unittest.defaultTestLoader.loadTestsFromTestCase(EnvelopeModels)
    stream=io.StringIO(); result=unittest.TextTestRunner(stream=stream,verbosity=2).run(suite)
    log=stream.getvalue(); assert len(log.encode())<=65536
    print(json.dumps(dict(source_sha256=EXPECTED,tests_run=result.testsRun,failures=len(result.failures),
      errors=len(result.errors),skips=len(result.skipped),success=result.wasSuccessful(),log=log,
      original_counterexample_input_bytes=28328,original_selected_JSON_bytes=166838,
      actual_probe_main_run=False,POSIX_IO='NOTRUN',host_software_read=False,
      actual_main_exit2_branch_AST_verified=True,kernel_alarm_certified=False)))
    return 0 if result.wasSuccessful() else 1

if __name__=='__main__':raise SystemExit(main())
