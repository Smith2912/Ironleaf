import copy,json,unittest
from pathlib import Path
from batch_adapter import BEGIN,END
from batch_gate import accept_batches
from log_acceptance import InvalidLog
B=json.loads(Path(__file__).with_name('batches.json').read_text())['batches']
def sample():
 out=bytearray(BEGIN)
 for i,b in enumerate(B):
  out.extend(f'IRONLEAF_BATCH_BEGIN {i}\n'.encode())
  target='unittests src/lib.rs' if b['target']==['--lib'] else 'tests/'+b['target'][1]+'.rs'
  out.extend(f'     Running {target} (/tmp/target/debug/deps/{b["exe"]}-abc123)\n\nrunning {len(b["cases"])} tests\n'.encode())
  for n in b['cases']:out.extend(f'test {n} ... ok\n'.encode())
  out.extend(f'\ntest result: ok. {len(b["cases"])} passed; 0 failed; 0 ignored; 0 measured; {42 if b["filter"] else 0} filtered out; finished in 0.00s\n'.encode())
  out.extend(f'IRONLEAF_BATCH_END {i} exit=0\n'.encode())
 return bytes(out)+END
class Tests(unittest.TestCase):
 def test_accept(self): self.assertEqual(accept_batches(sample(),B),45)
 def test_reject(self):
  s=sample(); name=B[1]['cases'][0].encode()
  bad=[s[:-1],s.replace(name,b'other',1),s.replace(name,name+b'\ntest '+name,1),s.replace(b'... ok',b'... ignored',1),s.replace(b'7 passed',b'6 passed',1),s.replace(b'IRONLEAF_BATCH_BEGIN 1\n',b'IRONLEAF_BATCH_BEGIN 2\n',1),s.replace(b'IRONLEAF_BATCH_END 1 exit=0',b'IRONLEAF_BATCH_END 1 exit=1',1),s.replace(b'ironleaf_host-abc123',b'other-abc123',1),s.replace(b'0 filtered out',b'1 filtered out',1),s.replace(b'running 7 tests',b'running 0 tests',1)]
  for value in bad:
   with self.subTest(value=value[:30]),self.assertRaises(InvalidLog):accept_batches(value,B)
 def test_duplicate_mapping(self):
  b=copy.deepcopy(B);b[1]['cases'][0]=b[1]['cases'][1]
  with self.assertRaises(InvalidLog):accept_batches(sample(),b)
if __name__=='__main__':unittest.main()
