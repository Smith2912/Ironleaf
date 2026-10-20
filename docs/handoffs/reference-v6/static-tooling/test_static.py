"""Original synthetic proof. No real Popen, Docker, javap, JVM or foreign class."""
import gzip,hashlib,importlib.util,io,json,os,struct,time,types,unittest,warnings,zipfile,zlib
from pathlib import Path
from unittest.mock import Mock,patch
HERE=Path(__file__).parent
spec=importlib.util.spec_from_file_location('static_original',HERE/'supervisor.py')
M=importlib.util.module_from_spec(spec);spec.loader.exec_module(M)
class Clock:
 def __init__(self,step=.001):self.now=0;self.step=step
 def __call__(self):self.now+=self.step;return self.now
def fake_capture(mode):
 clock=Clock(.2 if mode in ('stall','fault') else .001)
 proc=Mock(pid=4321);proc.poll.return_value=None if mode in ('stall','fault') else 0
 proc.stdout=Mock();proc.stdout.fileno.return_value=1
 proc.stderr=Mock();proc.stderr.fileno.return_value=2
 proc.wait.return_value=0
 if mode=='fault':
  proc.kill.side_effect=OSError()
  proc.wait.side_effect=M.subprocess.TimeoutExpired('synthetic',1)
  proc.stdout.close.side_effect=OSError()
 class Selector:
  def __init__(self):self.rows={}
  def register(self,f,event,data):self.rows[f.fileno()]=types.SimpleNamespace(fileobj=f,data=data)
  def get_map(self):return self.rows
  def select(self,wait):return [] if mode in ('stall','fault') else [(next(iter(self.rows.values())),1)]
  def unregister(self,f):self.rows.pop(f.fileno())
  def close(self):pass
 chunks={1:[b'SYNTHETIC_SECRET\n',b''],2:[b'']}
 def read(fd,n):
  if mode=='overflow':return b'x'*n
  return chunks[fd].pop(0)
 adapters={'subprocess':types.SimpleNamespace(PIPE=-1,Popen=Mock(return_value=proc),TimeoutExpired=M.subprocess.TimeoutExpired),
 'selectors':types.SimpleNamespace(DefaultSelector=Selector,EVENT_READ=1),
 'os':types.SimpleNamespace(getpid=lambda:1234,read=read),
 'Path':lambda p:types.SimpleNamespace(exists=lambda:False)}
 result=M.capture_cli(['synthetic-only'],clock,1,2,adapters)
 return result,proc,adapters['subprocess'].Popen
def fake_zip(names):
 stream=io.BytesIO()
 with warnings.catch_warnings():
  warnings.simplefilter('ignore')
  with zipfile.ZipFile(stream,'w',compression=zipfile.ZIP_DEFLATED) as out:
   for name,data in names:out.writestr(name,data)
 return stream.getvalue()
def block(name):
 return '  private java.lang.Object '+name+'();\n    descriptor: ()Ljava/lang/Object;\n    Code:\n       0: return\n'
A='class '+M.TARGETS[0][0]+' {\n'+block(M.TARGETS[0][1])+block(M.TARGETS[1][1])+block('UNSELECTED')+'}\n'
TEXT=A+'class '+M.TARGETS[2][0]+' {\n'+block('run')+'}\n'
class Synthetic(unittest.TestCase):
 def test_zip_identity_bounds(self):
  raw=fake_zip([('safe',b'abc')]);rows,cd=M.directory(raw,10,1000)
  self.assertEqual(M.member(raw,rows,cd,'safe',3),b'abc')
  for call in (lambda:M.directory(raw,0,1000),lambda:M.directory(raw,10,1),
    lambda:M.member(raw,rows,cd,'safe',2),lambda:M.member(raw,rows,cd,'safe',3,'0'*64),
    lambda:M.directory(fake_zip([('../escape',b'x')]),10,1000),
    lambda:M.directory(fake_zip([('same',b'a'),('same',b'b')]),10,1000)):
   with self.assertRaises(M.Refusal):call()
  bad=bytearray(raw);struct.pack_into('<H',bad,len(bad)-12,65535)
  with self.assertRaises(M.Refusal):M.directory(bytes(bad),100000,1000)
 def test_deflate_exact_crc_and_tail(self):
  raw=b'invented';comp=zlib.compressobj(wbits=-15);data=comp.compress(raw)+comp.flush()
  self.assertEqual(M.inflate(data,8,len(raw),zlib.crc32(raw)),raw)
  for args in ((data+b'tail',8,len(raw),zlib.crc32(raw)),(data,8,1,zlib.crc32(raw)),
               (data,8,len(raw),0),(data,9,len(raw),zlib.crc32(raw))):
   with self.assertRaises(M.Refusal):M.inflate(*args)
 def test_unique_selection_and_output_caps(self):
  raw,rows,missing=M.project(TEXT.encode());self.assertEqual(len(rows),3)
  self.assertEqual(missing,[]);self.assertNotIn(b'UNSELECTED',raw)
  changed=TEXT.replace(block(M.TARGETS[0][1]),block(M.TARGETS[0][1])*2)
  with self.assertRaises(M.Refusal):M.project(changed.encode())
  with self.assertRaises(M.Refusal):M.project(TEXT.replace('0: return','0: '+('x'*20000),1).encode())
  with self.assertRaises(M.Refusal):M.project(b'x'*(M.CAP+1))
  _,rows,missing=M.project(TEXT.replace('createDiscoverySupplier();','absent();',1).encode())
  self.assertEqual(len(rows),2);self.assertEqual(len(missing),1)
 def test_bounded_capture_and_confidentiality(self):
  (record,out,err),proc,spawn=fake_capture('normal')
  self.assertEqual(record['status'],'CAPTURED');self.assertEqual(out,b'SYNTHETIC_SECRET\n')
  self.assertNotIn(b'SYNTHETIC_SECRET',M.encode(record));spawn.assert_called_once()
  self.assertEqual(record['returncode'],0)
  (record,out,err),proc,spawn=fake_capture('overflow')
  self.assertEqual(record['status'],'REFUSED');self.assertTrue(record['overcap'])
  self.assertEqual(len(out),M.CAP);spawn.assert_called_once()
 def test_absolute_deadline_and_guarded_teardown(self):
  (record,_,_),proc,spawn=fake_capture('stall')
  self.assertEqual(record['status'],'REFUSED');self.assertTrue(record['timed_out'])
  proc.kill.assert_called_once();proc.wait.assert_called_once();spawn.assert_called_once()
  (record,_,_),proc,spawn=fake_capture('fault')
  self.assertEqual(record['status'],'REFUSED');self.assertTrue(record['teardown_errors'])
  self.assertTrue(record['raw_receipt_attempted_after_guarded_teardown'])
  self.assertIn('streams',record);proc.stderr.close.assert_called_once()
 def test_owned_cleanup_and_failure_preserved(self):
  name,labels,argv,create=M.specification('c'*32)
  row={'Name':'/'+name,'Config':{'Labels':labels},'Id':'a'*64,
       'State':{'Running':False,'Status':'created','Pid':0}}
  engine=Mock();engine.inspect.side_effect=[row,row,None]
  self.assertTrue(M.cleanup(engine,name,labels,'a'*64)['absence_verified'])
  engine.call.assert_called_once_with(['rm','a'*64],True)
  engine=Mock();engine.inspect.return_value=dict(row,Name='/unowned')
  with self.assertRaises(M.Refusal):M.cleanup(engine,name,labels,'a'*64)
  engine.call.assert_not_called()
  engine=Mock(records=[]);engine.inspect.return_value=None
  engine.call.side_effect=[(0,M.encode({'Id':M.IMAGE,'RepoDigests':[M.DIGEST]}),b''),M.Refusal('synthetic_create')]
  with patch.object(M,'cleanup',side_effect=M.Refusal('synthetic_cleanup')):
   report,projection=M.supervise(engine,'c'*32)
  self.assertEqual(report['status'],'REFUSED');self.assertEqual(projection,b'')
  self.assertEqual(report['error'],'synthetic_create')
  self.assertTrue(report['cleanup']['unresolved'])
 def test_allocation_binds_actual_source_and_scope(self):
  h=M.digest((HERE/'supervisor.py').read_bytes())
  value=dict(schema='ironleaf-authlib-static-analysis-allocation-v1',approved=True,
    classwide_opaque_approved=True,supervisor_sha256=h,tool_sha256=M.TOOL,
    parent_sha256=M.PARENT,method_limit=3,projection_limit=16384,
    expires_epoch=1200,token='c'*32,docker_sha256='d'*64)
  raw=M.encode(value);self.assertEqual(M.allocation(raw,M.digest(raw),h,1000)['token'],'c'*32)
  for key,bad in [('approved',1),('supervisor_sha256','0'*64),('parent_sha256','0'*64),
                  ('method_limit',True),('projection_limit',16385),('expires_epoch',1001)]:
   changed=M.encode(dict(value,**{key:bad}))
   with self.assertRaises(M.Refusal):M.allocation(changed,M.digest(changed),h,1000)
  with self.assertRaises(M.Refusal):M.allocation(raw,'0'*64,h,1000)
if __name__=='__main__':
 stream=io.StringIO();start=time.monotonic()
 result=unittest.TextTestRunner(stream=stream,verbosity=2).run(unittest.defaultTestLoader.loadTestsFromTestCase(Synthetic))
 proof={'schema':'ironleaf-authlib-original-synthetic-proof-v1','pid':os.getpid(),
 'methods':result.testsRun,'failures':len(result.failures),'errors':len(result.errors),
 'seconds':time.monotonic()-start,'stdout_stderr':stream.getvalue(),
 'real_child_or_Docker_or_JVM_calls':0,'foreign_binary_reads_or_extractions':0}
 raw=M.encode(proof);assert len(raw)<=8192
 M.store(HERE/'MOCK_PROOF-v2.json',raw,8192)
 print(raw.decode('ascii'),end='')
 raise SystemExit(0 if result.wasSuccessful() else 1)
