import io,json,os,subprocess,sys,tempfile,unittest
from pathlib import Path
from unittest import mock
import batch_adapter
from batch_gate import accept_batches
B=json.loads(Path(__file__).with_name('batches.json').read_text())['batches']
class Output:
 def __init__(self):self.buffer=io.BytesIO()
 def flush(self):pass
class Child:
 def __init__(self,raw=b'',rc=0): self.stdout=io.BytesIO(raw);self.rc=rc
 def wait(self):return self.rc
def payload(b):
 target='unittests src/lib.rs' if b['target']==['--lib'] else 'tests/'+b['target'][1]+'.rs'
 value=f'     Running {target} (/tmp/deps/{b["exe"]}-abc123)\nrunning {len(b["cases"])} tests\n'.encode()
 for name in b['cases']: value+=f'test {name} ... ok\n'.encode()
 return value+f'test result: ok. {len(b["cases"])} passed; 0 failed; 0 ignored; 0 measured; {1 if b["filter"] else 0} filtered out; finished in 0.00s\n'.encode()
class Tests(unittest.TestCase):
 def test_adapter_emits_parseable_batches_and_exact_argv(self):
  out=Output();seen=[]
  def fake(cmd,**kwargs):
   i=len(seen);b=B[i];seen.append(cmd)
   assert cmd[:3]==['fake-cargo','test','-p'] and cmd[3]==b['package']
   assert '--locked' in cmd and '--offline' in cmd and '-j1' in cmd
   assert ('--exact' in cmd)==b['exact']
   assert (cmd[cmd.index('--features')+1] if '--features' in cmd else None) == (','.join(b['features']) if b.get('features') else None)
   assert kwargs['stdout']==batch_adapter.subprocess.PIPE and kwargs['stderr']==batch_adapter.subprocess.STDOUT
   return Child(payload(b))
  with mock.patch.object(batch_adapter.sys,'argv',['batch_adapter.py','fake-cargo']),mock.patch.object(batch_adapter.sys,'stdout',out),mock.patch.object(batch_adapter.subprocess,'Popen',side_effect=fake):
   self.assertEqual(batch_adapter.main(),0)
  self.assertEqual(len(seen),len(B));self.assertEqual(accept_batches(out.buffer.getvalue(),B),77)
 def test_failed_child_does_not_emit_success_end(self):
  out=Output()
  with mock.patch.object(batch_adapter.sys,'argv',['x','fake-cargo']),mock.patch.object(batch_adapter.sys,'stdout',out),mock.patch.object(batch_adapter.subprocess,'Popen',return_value=Child(rc=19)):
   self.assertEqual(batch_adapter.main(),19)
  self.assertNotIn(batch_adapter.END,out.buffer.getvalue())
 def test_zero_wrong_or_missing_case_never_starts_next_batch(self):
  b=B[0];good=payload(b);name=b['cases'][0].encode()
  variants=[good.replace(f'running {len(b["cases"])} tests'.encode(),b'running 0 tests',1).replace(f'{len(b["cases"])} passed'.encode(),b'0 passed',1),
            good.replace(name,b'wrong_test',1),good.replace(b'test '+name+b' ... ok\n',b'',1)]
  for raw in variants:
   out=Output();seen=[]
   def fake(*args,**kwargs):seen.append(args[0]);return Child(raw)
   with self.subTest(raw=raw[:60]),mock.patch.object(batch_adapter.sys,'argv',['x','fake-cargo']),mock.patch.object(batch_adapter.sys,'stdout',out),mock.patch.object(batch_adapter.json,'loads',return_value={'batches':B[:2]}),mock.patch.object(batch_adapter.subprocess,'Popen',side_effect=fake):
    self.assertEqual(batch_adapter.main(),65)
   self.assertEqual(len(seen),1)
   self.assertNotIn(b'IRONLEAF_BATCH_BEGIN 1\n',out.buffer.getvalue())
   self.assertNotIn(batch_adapter.END,out.buffer.getvalue())
 def test_capped_batch_never_starts_next_batch(self):
  out=Output();seen=[]
  def fake(*args,**kwargs):seen.append(args[0]);return Child(b'x'*200)
  with mock.patch.object(batch_adapter.sys,'argv',['x','fake-cargo']),mock.patch.object(batch_adapter.sys,'stdout',out),mock.patch.object(batch_adapter.json,'loads',return_value={'batches':B[:2]}),mock.patch('log_acceptance.MAX_BYTES',100),mock.patch.object(batch_adapter.subprocess,'Popen',side_effect=fake):
   self.assertEqual(batch_adapter.main(),65)
  self.assertEqual(len(seen),1)
  self.assertNotIn(batch_adapter.END,out.buffer.getvalue())
 @unittest.skipUnless(os.name == 'posix', 'owned Linux synthetic subprocess only')
 def test_isolated_child_imports_pinned_siblings_and_stops_before_next(self):
  with tempfile.TemporaryDirectory() as directory:
   marker=Path(directory)/'calls';fake=Path(directory)/'fake-cargo'
   raw=payload(B[0]); name=B[0]['cases'][0].encode()
   raw=raw.replace(b'test '+name+b' ... ok\n',b'',1)
   fake.write_text('#!'+sys.executable+'\nimport os,sys\nwith open(os.environ["FAKE_MARKER"],"a") as f: f.write("x")\nsys.stdout.buffer.write('+repr(raw)+')\n',encoding='utf-8')
   fake.chmod(0o700)
   env=os.environ.copy();env['FAKE_MARKER']=str(marker)
   child=subprocess.run([sys.executable,'-I','-S','-B',str(Path(batch_adapter.__file__).resolve()),str(fake)],cwd=directory,env=env,stdin=subprocess.DEVNULL,stdout=subprocess.PIPE,stderr=subprocess.PIPE,timeout=5,check=False)
   self.assertEqual(child.returncode,65)
   self.assertEqual(marker.read_text(encoding='utf-8'),'x')
   self.assertNotIn(b'ModuleNotFoundError',child.stderr)
   self.assertNotIn(b'IRONLEAF_BATCH_BEGIN 1\n',child.stdout)
   self.assertNotIn(batch_adapter.END,child.stdout)
if __name__=='__main__':unittest.main()
