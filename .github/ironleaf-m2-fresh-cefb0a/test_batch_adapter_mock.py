import io,json,unittest
from pathlib import Path
from unittest import mock
import batch_adapter
from batch_gate import accept_batches
B=json.loads(Path(__file__).with_name('batches.json').read_text())['batches']
class Output:
 def __init__(self):self.buffer=io.BytesIO()
 def flush(self):pass
class Tests(unittest.TestCase):
 def test_adapter_emits_parseable_batches_and_exact_argv(self):
  out=Output();seen=[]
  def fake(cmd,**kwargs):
   i=len(seen);b=B[i];seen.append(cmd)
   assert cmd[:3]==['fake-cargo','test','-p'] and cmd[3]==b['package']
   assert '--locked' in cmd and '--offline' in cmd and '-j1' in cmd
   assert ('--exact' in cmd)==b['exact']
   assert (cmd[cmd.index('--features')+1] if '--features' in cmd else None) == (','.join(b['features']) if b.get('features') else None)
   target='unittests src/lib.rs' if b['target']==['--lib'] else 'tests/'+b['target'][1]+'.rs'
   out.buffer.write(f'     Running {target} (/tmp/deps/{b["exe"]}-abc123)\nrunning {len(b["cases"])} tests\n'.encode())
   for n in b['cases']:out.buffer.write(f'test {n} ... ok\n'.encode())
   out.buffer.write(f'test result: ok. {len(b["cases"])} passed; 0 failed; 0 ignored; 0 measured; {1 if b["filter"] else 0} filtered out; finished in 0.00s\n'.encode())
   return type('Child',(),{'wait':lambda self:0})()
  with mock.patch.object(batch_adapter.sys,'argv',['batch_adapter.py','fake-cargo']),mock.patch.object(batch_adapter.sys,'stdout',out),mock.patch.object(batch_adapter.subprocess,'Popen',side_effect=fake):
   self.assertEqual(batch_adapter.main(),0)
  self.assertEqual(len(seen),43);self.assertEqual(accept_batches(out.buffer.getvalue(),B),79)
 def test_failed_child_does_not_emit_success_end(self):
  out=Output()
  with mock.patch.object(batch_adapter.sys,'argv',['x','fake-cargo']),mock.patch.object(batch_adapter.sys,'stdout',out),mock.patch.object(batch_adapter.subprocess,'Popen',return_value=type('Child',(),{'wait':lambda self:19})()):
   self.assertEqual(batch_adapter.main(),19)
  self.assertNotIn(batch_adapter.END,out.buffer.getvalue())
if __name__=='__main__':unittest.main()
