import io,json,unittest
from unittest import mock
import focused_adapter
from pathlib import Path
from focused_adapter import BEGIN,END,verify_list
from focused_gate import accept_focused
from log_acceptance import InvalidLog
ROWS=json.loads(Path(__file__).with_name('focused_cases.json').read_text())['cases']
def sample():
 out=bytearray(BEGIN)
 for i,r in enumerate(ROWS):
  target='unittests src/lib.rs' if '--lib' in r['target'] else 'tests/'+r['target'][1]+'.rs'
  h=f'     Running {target} (/tmp/target/debug/deps/{r["exe"]}-abc123)\n'
  out.extend(f'IRONLEAF_FOCUSED_LIST {i}\n{h}{r["case"]}: test\n\n1 test, 0 benchmarks\nIRONLEAF_FOCUSED_TEST {i}\n{h}\nrunning 1 test\ntest {r["case"]} ... ok\n\ntest result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 9 filtered out; finished in 0.00s\nIRONLEAF_FOCUSED_DONE {i}\n'.encode())
 return bytes(out)+END
class FocusedGateTests(unittest.TestCase):
 def test_every_case_must_pass_once(self):
  raw=sample()
  for row in ROWS:
   name=row['case'].encode()
   for replacement in [b'ignored', b'FAILED']:
    changed=raw.replace(b'test '+name+b' ... ok',b'test '+name+b' ... '+replacement,1)
    with self.subTest(case=row['case'],result=replacement),self.assertRaises(InvalidLog):accept_focused(changed,ROWS)
 def test_package_manifest_feature_binding_is_exact(self):
  focused_adapter.validate_selection(ROWS)
  for index,field,value in [(0,'manifest','../Cargo.toml'),(0,'manifest','scratch/auth-admission-candidate/Cargo.toml'),(0,'target',['--lib','--features','native-http']),(5,'manifest','scratch/auth-admission-candidate/Cargo.toml'),(12,'manifest','scratch/auth-admission-candidate/Cargo.toml'),(12,'target',['--lib','--features','native-http']),(12,'target',['--lib','--features','shared-play']),(12,'package','ironleaf-host'),(0,'target',['--lib'])]:
   rows=[dict(r) for r in ROWS];rows[index][field]=value
   with self.subTest(index=index,field=field),self.assertRaises(InvalidLog):accept_focused(sample(),rows)
 def test_exact_all(self):self.assertEqual(accept_focused(sample(),ROWS),13)
 def test_reject_missing_duplicate_and_wrong_executable(self):
  raw=sample(); name=ROWS[0]['case'].encode(); exe=ROWS[0]['exe'].encode()
  bad=[raw[:-1],raw.replace(name+b': test',b'missing: test',1),raw.replace(name+b': test',name+b': test\n'+name+b': test',1),raw.replace(exe+b'-abc123',b'wrong-abc123',1),raw.replace(b'... ok',b'... ignored',1),raw.replace(b'1 test, 0 benchmarks',b'0 tests, 0 benchmarks',1)]
  for x in bad:
   with self.subTest(x=x[:20]),self.assertRaises(InvalidLog):accept_focused(x,ROWS)
 def test_discovery_overflow_closes_pipe_and_defers_child_reap(self):
  child=mock.Mock();child.stdout=io.BytesIO(b'x'*1025)
  sink=mock.Mock();sink.buffer=io.BytesIO()
  with mock.patch.object(focused_adapter.subprocess,'Popen',return_value=child),mock.patch.object(focused_adapter.sys,'stderr',sink):
   self.assertIsNone(focused_adapter.discover(['fake'],limit=1024))
  self.assertIn(b'class=overflow',sink.buffer.getvalue())
  self.assertTrue(child.stdout.closed)
  child.wait.assert_not_called()
 def test_discovery_failure_emits_only_bounded_redacted_diagnostics(self):
  payload=(b"error[E0277]: token=secret-value\n --> crates/ironleaf-integration/src/shared_motion.rs:19:23\n"
           b"error[E0308]: private-value\n --> /secret/path.rs:8:4\n")
  for data,limit,rc,reason in [(payload,1024,17,b"exit"),(payload+b"x"*100,110,0,b"overflow")]:
   child=mock.Mock();child.stdout=io.BytesIO(data);child.wait.return_value=rc
   sink=mock.Mock();sink.buffer=io.BytesIO()
   with self.subTest(reason=reason),mock.patch.object(focused_adapter.subprocess,'Popen',return_value=child),mock.patch.object(focused_adapter.sys,'stderr',sink):
    self.assertIsNone(focused_adapter.discover(['fake'],limit=limit))
    output=sink.buffer.getvalue()
    self.assertIn(reason,output);self.assertIn(b'rustc_error_code=E0277',output)
    self.assertIn(b'crates/ironleaf-integration/src/shared_motion.rs:19:23',output)
    self.assertNotIn(b'secret-value',output);self.assertNotIn(b'private-value',output);self.assertNotIn(b'/secret/',output)
    self.assertIn(b'status=unknown' if reason==b'overflow' else b'status=17',output)
    self.assertLess(len(output),1024)
   if reason==b'overflow':child.wait.assert_not_called()
   else:child.wait.assert_called_once()
 def test_uncoded_errors_report_only_fixed_category_and_inventory_location(self):
  raw=(b"error: cannot find macro `secret-value` in this scope\n"
       b" --> crates/ironleaf-integration/src/shared_motion.rs:19:23\n"
       b"error: could not compile secret-value\n"
       b"error: password is my-private-value on private.example.net in /home/a b/private\n --> /secret/path.rs:3:9\n")
  sink=mock.Mock();sink.buffer=io.BytesIO()
  with mock.patch.object(focused_adapter.sys,'stderr',sink):
   focused_adapter.failure_diagnostics(raw,'exit',101)
  output=sink.buffer.getvalue()
  self.assertIn(b'uncoded_category=missing_macro location=crates/ironleaf-integration/src/shared_motion.rs:19:23',output)
  self.assertIn(b'uncoded_category=cargo_compile_summary',output)
  self.assertIn(b'uncoded_category=unknown',output)
  for secret in (b'secret-value',b'private-value',b'/secret/',b'private.example.net',b'/home/a',b'b/private'):
   self.assertNotIn(secret,output)
  examples=[(b"error: cannot find macro `password is my-private-value` at /home/a b/private",b"missing_macro"),
            (b"error: unexpected closing delimiter private.example.net",b"syntax_unexpected_close"),
            (b"error: lifetime may not live long enough",b"lifetime"),
            (b"error: no rules expected `secret-value`",b"macro_rules"),
            (b"error: environment variable secret-value not defined",b"environment_variable"),
            (b"error: unsupported private-value",b"unknown")]
  for line,expected in examples:
   with self.subTest(line=line):self.assertEqual(focused_adapter.uncoded_category(line),expected)
 def test_structured_codes_never_emit_unknown_fields_or_prose(self):
  record={'reason':'compiler-message','package_id':'password is my-private-value','message':{'level':'error','code':{'code':'dead_code'},'message':'secret-value private.example.net /home/a b/private','rendered':'secret-value','spans':[{'file_name':'crates/ironleaf-integration/src/shared_motion.rs','line_start':19,'column_start':23,'is_primary':True,'text':'secret-value'}]}}
  raw=(json.dumps(record)+'\n').encode()
  sink=mock.Mock();sink.buffer=io.BytesIO()
  with mock.patch.object(focused_adapter.sys,'stderr',sink):focused_adapter.failure_diagnostics(raw,'exit',101)
  out=sink.buffer.getvalue()
  self.assertIn(b'structured_code=dead_code location=crates/ironleaf-integration/src/shared_motion.rs:19:23',out)
  for secret in (b'secret-value',b'my-private-value',b'private.example.net',b'/home/a',b'b/private'):self.assertNotIn(secret,out)
  record['message']['code']['code']='private-value';record['message']['spans'][0]['file_name']='/secret/path.rs'
  with mock.patch.object(focused_adapter.sys,'stderr',sink):focused_adapter.failure_diagnostics((json.dumps(record)+'\n').encode(),'exit',101)
  self.assertIn(b'structured_code=unknown',sink.buffer.getvalue());self.assertNotIn(b'/secret/',sink.buffer.getvalue())
  self.assertEqual(focused_adapter.discovery_text(b'{"reason":"build-finished","success":true}\nlist\n'),b'list\n')
  for bad in (b'{bad}\n',b'{"reason":"unknown"}\n',b'{"reason":"compiler-artifact"}\n',b'{"reason":"build-finished","success":true,"success":true}\n',b'{"reason":"compiler-message","message":{"level":"error"}}\n'):
   with self.subTest(bad=bad),self.assertRaises(ValueError):focused_adapter.discovery_text(bad)
 def test_list_failure_classification_is_fail_closed(self):
  self.assertEqual(focused_adapter.list_failure_kind(ValueError('missing or extra listed case')),'selector')
  self.assertEqual(focused_adapter.list_failure_kind(ValueError('invalid list count')),'selector')
  self.assertEqual(focused_adapter.list_failure_kind(ValueError('wrong or ambiguous list executable')),'protocol')
 def test_discovery_spawn_and_signal_are_classified_without_child_text(self):
  sink=mock.Mock();sink.buffer=io.BytesIO()
  with mock.patch.object(focused_adapter.subprocess,'Popen',side_effect=OSError('secret-value')),mock.patch.object(focused_adapter.sys,'stderr',sink):
   self.assertIsNone(focused_adapter.discover(['fake']))
  self.assertIn(b'class=spawn status=unknown signal=unknown truncated=unknown timeout=unknown',sink.buffer.getvalue())
  self.assertNotIn(b'secret-value',sink.buffer.getvalue())
  child=mock.Mock();child.stdout=io.BytesIO(b'error[E0277]: secret-value\n');child.wait.return_value=-9
  sink.buffer=io.BytesIO()
  with mock.patch.object(focused_adapter.subprocess,'Popen',return_value=child),mock.patch.object(focused_adapter.sys,'stderr',sink):
   self.assertIsNone(focused_adapter.discover(['fake']))
  self.assertIn(b'class=signal status=-9 signal=9',sink.buffer.getvalue())
  self.assertNotIn(b'secret-value',sink.buffer.getvalue())
 def test_discovery_exact_limit_and_eof_is_accepted(self):
  child=mock.Mock();child.stdout=io.BytesIO(b'x'*1024);child.wait.return_value=0
  with mock.patch.object(focused_adapter.subprocess,'Popen',return_value=child):
   self.assertEqual(focused_adapter.discover(['fake'],limit=1024),b'x'*1024)
  child.wait.assert_called_once()
 def test_reject_duplicate_selection(self):
  rows=[dict(r) for r in ROWS];rows.append(dict(rows[0]))
  with self.assertRaises(InvalidLog):accept_focused(sample(),rows)
if __name__=='__main__':unittest.main()
