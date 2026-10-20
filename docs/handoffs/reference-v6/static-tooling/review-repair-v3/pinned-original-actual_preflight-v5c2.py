
import os,sys,json,time,stat,socket,hashlib,subprocess,importlib.util,io,gzip,tarfile,shutil,uuid,selectors,re
from pathlib import Path
base=Path('/workspace/ironleaf-vanilla-reference-26-3-20261019/standard-server-source-v5')
capture=Path('/tmp/ironleaf-reference-capture-20261019')
metadata_root=Path(__file__).absolute().parent
out=metadata_root/'actual-admission-v5c2'
assert not out.exists(),'exclusive evidence collision'
out.mkdir(mode=0o700)
def write(name,obj):
 p=out/name
 raw=(json.dumps(obj,sort_keys=True,indent=2)+'\n').encode('ascii')
 assert metadata_used()+len(raw)<=METADATA_CAP, 'aggregate metadata allowance'
 with p.open('xb')as f:
  f.write(raw);f.flush();os.fsync(f.fileno())
 p.chmod(0o400)
def sha(b):return hashlib.sha256(b).hexdigest()
def stamp(s):return [s.st_dev,s.st_ino,s.st_mode,s.st_nlink,s.st_uid,s.st_size,s.st_mtime_ns,s.st_ctime_ns]
def read(p,expected=None,cap=150000000,exact_identity=None):
 a=p.lstat()
 assert stat.S_ISREG(a.st_mode)and a.st_nlink==1 and a.st_uid==1000 and a.st_size<=cap,str(p)
 fd=os.open(p,os.O_RDONLY|os.O_NOFOLLOW)
 try:
  assert stamp(os.fstat(fd))==stamp(a)
  h=hashlib.sha256();chunks=[];n=0
  while True:
   b=os.read(fd,1048576)
   if not b:break
   n+=len(b);assert n<=cap;h.update(b);chunks.append(b)
  assert stamp(os.fstat(fd))==stamp(a)==stamp(p.lstat())
 finally:os.close(fd)
 raw=b''.join(chunks)
 assert n==a.st_size
 if expected:assert h.hexdigest()==expected,(str(p),h.hexdigest(),expected)
 if exact_identity:
  assert a.st_dev==exact_identity['device']and a.st_ino==exact_identity['inode']and a.st_size==exact_identity['bytes']and stat.S_IMODE(a.st_mode)==int(exact_identity['mode'],8)
 return raw,{'path':str(p),'bytes':n,'sha256':h.hexdigest(),'identity':stamp(a)}

METADATA_CAP = 294912  # Explicit preparation/admission ledger; not the frozen capture cap.
CAPTURE_METADATA_ALLOWANCE = 98304
COMBINED_METADATA_ALLOWANCE = METADATA_CAP + CAPTURE_METADATA_ALLOWANCE
PREPARATION_ROOTS = (Path('/tmp/ironleaf-reference-v5-actual-20261020'),
                     Path('/tmp/ironleaf-reference-v5b-preparation-20261020-root01'),
                     Path('/tmp/ironleaf-reference-v5c-preparation-20261020-root01'),
                     metadata_root)
CAPTURE_CAP = 16384
FINAL_RECEIPT_RESERVE = 16384

def metadata_used():
 seen=set();total=0;count=0
 for directory in PREPARATION_ROOTS:
  assert directory.is_dir() and not directory.is_symlink(), 'metadata root boundary'
  for p in directory.rglob('*'):
   info=p.lstat()
   assert not stat.S_ISLNK(info.st_mode), 'metadata link'
   if stat.S_ISREG(info.st_mode):
    assert info.st_nlink==1, 'metadata hardlink'
    key=(info.st_dev,info.st_ino)
    if key in seen:continue
    seen.add(key);total+=info.st_size;count+=1
    assert count<=256 and total<=METADATA_CAP, 'metadata ledger bound'
 return total

def classify_absence(name, code, stdout, stderr, timed_out=False, overcap=False):
 """Exact frozen missing-object grammar; metadata only, no daemon operations."""
 if type(name) is not str or re.fullmatch(r'ironleaf-standard-reference-[0-9a-f]{32}',name) is None:
  return False
 if type(code) is not int or code != 1 or type(timed_out) is not bool or type(overcap) is not bool:
  return False
 if timed_out or overcap or type(stdout) is not bytes or type(stderr) is not bytes:
  return False
 if len(stdout)+len(stderr)>CAPTURE_CAP:
  return False
 try:
  stdout.decode('ascii'); error=stderr.decode('ascii').strip()
 except UnicodeDecodeError:
  return False
 allowed=tuple(prefix+description+name
               for prefix in ('Error: ','Error response from daemon: ')
               for description in ('No such container: ','No such object: '))
 return not stdout.strip() and error in allowed


def cli_deadlines(start):
 """The single CLI window includes four seconds of IO/work and one second of cleanup."""
 return start+4.0,start+5.0

def capture_metadata_cli(argv, environment, receipt_name):
 """Owned CLI only: work4s + teardown1s; raw metadata attempt precedes admission."""
 assert receipt_name in ('image-response-v5b.json','name-response-v5b.json')
 assert metadata_used()+2*CAPTURE_CAP+4096+FINAL_RECEIPT_RESERVE<=METADATA_CAP, 'metadata capture headroom'
 assert not (out/receipt_name).exists(), 'response destination collision'
 started_cli=time.monotonic()
 work_end,end=cli_deadlines(started_cli)
 process=None; selector=None
 streams={'stdout':bytearray(),'stderr':bytearray()}
 evidence={'argv':list(argv),'parent_pid':os.getpid(),'started_monotonic':started_cli,
           'work_seconds':4,'cleanup_seconds':1,'configured_total_seconds':5,
           'combined_capture_max_bytes':CAPTURE_CAP,'timed_out':False,
           'overcap':False,'signals_sent':0,'capture_errors':[],'teardown_errors':[]}
 def error(stage,value,cleanup=False):
  evidence['teardown_errors' if cleanup else 'capture_errors'].append(
   {'stage':stage,'type':type(value).__name__})
 def guarded(stage,operation,default=None):
  try:return operation()
  except BaseException as value:
   error(stage,value,True);return default
 try:
  process=subprocess.Popen(argv,env=environment,stdout=subprocess.PIPE,stderr=subprocess.PIPE,start_new_session=True)
  evidence.update(pid=process.pid,pgid=process.pid)
  selector=selectors.DefaultSelector()
  selector.register(process.stdout,selectors.EVENT_READ,'stdout')
  selector.register(process.stderr,selectors.EVENT_READ,'stderr')
  while selector.get_map():
   if time.monotonic()>=work_end:
    evidence['timed_out']=True;break
   for key,_ in selector.select(min(.05,max(0,work_end-time.monotonic()))):
    remaining=CAPTURE_CAP-sum(len(v)for v in streams.values())
    block=os.read(key.fileobj.fileno(),min(4096,remaining+1))
    if not block:
     selector.unregister(key.fileobj);continue
    streams[key.data].extend(block[:remaining])
    if len(block)>remaining:
     evidence['overcap']=True
     evidence['overflow_probe_bytes_not_retained']=len(block)-remaining
     break
   if evidence['overcap']:break
  if process.poll() is None and not evidence['timed_out'] and not evidence['overcap']:
   try:process.wait(timeout=max(.001,work_end-time.monotonic()))
   except subprocess.TimeoutExpired as value:
    evidence['timed_out']=True;error('work_wait',value)
 except BaseException as value:
  error('capture',value)
 finally:
  if selector is not None:guarded('selector_close',selector.close)
  if process is not None:
   if guarded('poll_before_cleanup',process.poll) is None:
    # A failed signal is evidence, never grounds to skip wait/close/raw recording.
    evidence['signals_sent']+=1
    guarded('kill_owned_CLI',process.kill)
   remaining=end-time.monotonic()
   if remaining>0:guarded('wait_owned_CLI',lambda:process.wait(timeout=remaining))
   else:error('cleanup_deadline',TimeoutError(),True)
   guarded('stdout_close',process.stdout.close)
   guarded('stderr_close',process.stderr.close)
   code=guarded('poll_after_cleanup',process.poll)
   evidence.update(returncode=code,reaped=code is not None,
     fresh_proc_absent=guarded('proc_absence',lambda:not Path('/proc/%d'%process.pid).exists(),False))
  for key,value in streams.items():
   value=bytes(value)
   evidence[key]={'bytes':len(value),'raw_hex':value.hex(),'sha256':sha(value)}
  evidence['CLI_io_and_teardown_seconds']=time.monotonic()-started_cli
  evidence['CLI_deadline_overrun']=evidence['CLI_io_and_teardown_seconds']>5
  evidence['stored_streams_are_prefix_on_overcap']=evidence['overcap']
  evidence['complete_raw_capture']=not evidence['timed_out'] and not evidence['overcap'] and not evidence['capture_errors']
  evidence['raw_receipt_attempted_after_guarded_teardown']=True
  # Filesystem receipt emission is separately measured; it is not called CLI work.
  receipt_started=time.monotonic()
  receipt_written=False
  try:
   write(receipt_name,evidence)
   receipt_written=True
  except BaseException as value:
   error('raw_receipt_write',value,True)
  evidence['receipt_emission_seconds']=time.monotonic()-receipt_started
 admitted=(receipt_written and evidence['complete_raw_capture'] and not evidence['teardown_errors']
           and not evidence['CLI_deadline_overrun'] and evidence.get('reaped')
           and evidence.get('fresh_proc_absent'))
 assert admitted, 'bounded metadata CLI or teardown/receipt failed'
 return evidence,bytes(streams['stdout']),bytes(streams['stderr'])

report={'schema':'ironleaf-v5-fresh-preflight-v1','pid':os.getpid(),'host':socket.gethostname(),'started_utc':time.strftime('%Y-%m-%dT%H:%M:%SZ',time.gmtime()),'rearm_performed':False,'reference_invocations':0,'managed_readiness':'unknown; environment_status tool unavailable; explicitly retained admission gap, no fabricated readiness'}
try:
 assert socket.gethostname()=='9862c0a60817'
 pins={'RUN_PROPOSAL-v5.json':'e06798429f6a7b3f0a3879b4c1dd9081ef10eca932ed91a98a386580f2348481','REARM_PLAN-v5.json':'011680348ff5d2a1101dbed859f3a9c288ffd9c7717b8c84fe923c2c6bd77631','SOURCE_HASHES-v5.json':'6fe80ffda4ff9b73edc8e541bec30435857d2b5cd676f9141a36749b1f912370'}
 checked={}
 for n,h in pins.items():checked[n]=read(base/n,h)[1]
 source_doc=json.loads((base/'SOURCE_HASHES-v5.json').read_bytes())
 for n,r in source_doc['sources'].items():checked[n]=read(base/n,r['sha256'],exact_identity=r)[1]
 for n,r in source_doc['frozen_sources_unchanged'].items():checked['frozen/'+n]=read(Path('/workspace/reference-runtime-qualification')/n,r['sha256'],exact_identity=r)[1]
 report['source_checks']=checked
 plan=json.loads((base/'REARM_PLAN-v5.json').read_bytes())
 for ancestor in [Path('/'),Path('/tmp'),capture]:
  assert stat.S_ISDIR(ancestor.lstat().st_mode)
 cs=capture.lstat();assert cs.st_uid==1000 and stat.S_IMODE(cs.st_mode)==0o700
 assert set(p.name for p in capture.iterdir())==set(plan['current_ten_files_exact'])
 current={}
 payload={}
 for n,r in plan['current_ten_files_exact'].items():
  raw,info=read(capture/n,r['sha256'],exact_identity=r);current[n]=info
  if n in plan['archive_members']:payload[n]=raw
 report['capture_before']=current
 arc,arcinfo=read(base/'prior-attempt-bf4cbacb.tar.gz','09f6a6424c52c151aad6a3401be73aa6e950f933d9813bdf0cfb96dfdabe79c5',cap=28513,exact_identity=plan['staged_new_archive'])
 import zlib
 dec=zlib.decompressobj(31);decoded=dec.decompress(arc,262145)
 assert len(decoded)<=262144 and dec.eof and not dec.unused_data and not dec.unconsumed_tail
 members={}
 with tarfile.open(fileobj=io.BytesIO(decoded),mode='r:')as archive:
  for member in archive:
   assert member.isfile()and member.name not in members and '/'not in member.name and member.size<=131072
   raw=archive.extractfile(member).read(member.size+1);assert len(raw)==member.size
   members[member.name]={'bytes':len(raw),'sha256':sha(raw)}
   if member.name in payload:assert raw==payload[member.name]
 assert len(members)==7 and set(plan['archive_members'])<set(members),(len(members),list(members))
 for n,r in plan['archive_members'].items():assert members[n]==r
 report['archive_before_rearm']={'archive':arcinfo,'decompressed_bytes':len(decoded),'members':members}
 staged,si=read(base/'RESERVATION-v5.staged.json','7c10f3530eacd134a3c1c694ee68fe3a1635560d738a9420d17ce3f939112e03',cap=988,exact_identity=plan['staged_replacement_reservation'])
 report['staged_reservation']=si
 active=[]
 for p in Path('/proc').iterdir():
  if not p.name.isdigit():continue
  try:
   comm=(p/'comm').read_text().strip();state=(p/'stat').read_text().rsplit(')',1)[1].split()[0]
   if comm in ['cargo','rustc','rustup','clippy-driver','java','javac']and state!='Z':active.append({'pid':int(p.name),'comm':comm})
  except (FileNotFoundError,PermissionError,ProcessLookupError):pass
 assert not active,active
 assert not Path('/proc/805494').exists()
 report['active_compilers_or_JVMs']=active
 sys.path.insert(0,str(base))
 import standard_server_profile as m
 assert m.source_scope()=='7d7e19174048fd03d572cd4a97f83b86e1568b61bbc090b90cf82b263fbc2367'
 report['source_scope_sha256']=m.source_scope()
 report['JDK_before']=m.tree.verified(m.JDK,time.monotonic()+10)
 report['JAR_before']=m.inner_console.jar_identity(m.JAR,time.monotonic()+5)
 env=m.qualified.clean_environment(os.environ)
 argv=[m.qualified.DOCKER,'--host='+m.qualified.SOCKET,'image','inspect','--format',m.qualified.IMAGE_FORMAT,m.qualified.IMAGE_ID]
 image_response,image_stdout,image_stderr=capture_metadata_cli(argv,env,'image-response-v5b.json')
 report['image_response_receipt']='image-response-v5b.json'
 assert image_response['returncode']==0 and not image_stderr.strip(), 'image metadata response'
 image=json.loads(image_stdout)
 assert image['Id']==m.qualified.IMAGE_ID and m.qualified.IMAGE_DIGEST in image['RepoDigests']and image['Os']=='linux'and image['Architecture']=='amd64'and not image['Volumes']
 report['image']=image
 token=uuid.uuid4().hex
 name='ironleaf-standard-reference-'+token
 argv=[m.qualified.DOCKER,'--host='+m.qualified.SOCKET,'container','inspect','--format','{{.Id}}',name]
 report['planned_token']=token;report['exact_name_queried']=name
 name_response,name_stdout,name_stderr=capture_metadata_cli(argv,env,'name-response-v5b.json')
 report['name_response_receipt']='name-response-v5b.json'
 assert classify_absence(name,name_response['returncode'],name_stdout,name_stderr,name_response['timed_out'],name_response['overcap']), 'exact container absence not established'
 report['exact_new_container_absence']={'name':name,'exit':name_response['returncode'],'classifier':'exact frozen grammar; bounded whitespace-only stdout; strict ASCII exact whole stderr'}
 report['resource_freshness']={'available_bytes_tmp':shutil.disk_usage('/tmp').free,'capture_reservations_existing_and_hash_verified':True,'memory_info':Path('/proc/meminfo').read_text(),'cpu_count':os.cpu_count()}
 assert report['resource_freshness']['available_bytes_tmp']>536870912
 report.update(status='PASS_BEFORE_REARM',planned_token=token,original_total_temp_bytes=536870912,source_directory=str(base))
 write('PREFLIGHT-v5b.json',report)
 print(json.dumps({'status':report['status'],'pid':os.getpid(),'evidence_root':str(out),'planned_token':token,'jdk':report['JDK_before'],'jar':report['JAR_before'],'prior_archive_members':list(members),'no_reference_attempt_started':True},indent=2))
except Exception as e:
 report.update(status='REFUSED_BEFORE_REARM',error=type(e).__name__+':'+str(e))
 write('PREFLIGHT-v5b.json',report)
 print(json.dumps({'status':report['status'],'pid':os.getpid(),'error':report['error'],'evidence':str(out/'PREFLIGHT-v5b.json'),'rearm':False,'invocations':0},indent=2))
 sys.exit(78)
