import json,unittest
from pathlib import Path
from focused_adapter import BEGIN,END,verify_list
from focused_gate import accept_focused
from log_acceptance import InvalidLog
ROWS=json.loads(Path(__file__).with_name('focused_cases.json').read_text())['cases']
def sample():
 out=bytearray(BEGIN)
 for i,r in enumerate(ROWS):
  target='unittests src/lib.rs' if r['target']==['--lib'] else 'tests/'+r['target'][1]+'.rs'
  h=f'     Running {target} (/tmp/target/debug/deps/{r["exe"]}-abc123)\n'
  out.extend(f'IRONLEAF_FOCUSED_LIST {i}\n{h}{r["case"]}: test\n\n1 test, 0 benchmarks\nIRONLEAF_FOCUSED_TEST {i}\n{h}\nrunning 1 test\ntest {r["case"]} ... ok\n\ntest result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 9 filtered out; finished in 0.00s\nIRONLEAF_FOCUSED_DONE {i}\n'.encode())
 return bytes(out)+END
class FocusedGateTests(unittest.TestCase):
 def test_exact_all(self):self.assertEqual(accept_focused(sample(),ROWS),39)
 def test_reject_missing_duplicate_and_wrong_executable(self):
  raw=sample(); name=ROWS[0]['case'].encode(); exe=ROWS[0]['exe'].encode()
  bad=[raw[:-1],raw.replace(name+b': test',b'missing: test',1),raw.replace(name+b': test',name+b': test\n'+name+b': test',1),raw.replace(exe+b'-abc123',b'wrong-abc123',1),raw.replace(b'... ok',b'... ignored',1),raw.replace(b'1 test, 0 benchmarks',b'0 tests, 0 benchmarks',1)]
  for x in bad:
   with self.subTest(x=x[:20]),self.assertRaises(InvalidLog):accept_focused(x,ROWS)
 def test_reject_duplicate_selection(self):
  rows=[dict(r) for r in ROWS];rows[1]=rows[0]
  with self.assertRaises(InvalidLog):accept_focused(sample(),rows)
if __name__=='__main__':unittest.main()
