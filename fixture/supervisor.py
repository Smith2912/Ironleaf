# Original outer owner. PREPARED FOR REVIEW ONLY. No privileged/alternate backend.
import base64,hashlib,json,os,pathlib,resource,select,subprocess,sys,threading,time,uuid
ROOT=pathlib.Path(__file__).resolve().parent
IMAGE='python@sha256:70729b46c69b4f1e97c4822c1af3df53a1476cf5ddc6c087c0c10bc3a5678c2f'
CASES=('tcp-no-key','tcp-tail-refusal','tcp-malformed-key','tcp-rejected-pair','tcp-eof-before-key','tcp-eof-after-cipher','tls-valid-drop','tls-cancel','tls-deadline','tls-future-drop','tls-name-mismatch','tls-bad-uuid','tls-malformed-body','tls-wrong-san','tls-unknown-ca','tls-redirect','tls-eof-await','tls-eof-held','diag-full','diag-early-ack','diag-pending-rst','encrypted-continuation')
DOCKER=['docker','--host=unix:///var/run/docker.sock']
ENV={'PATH':'/usr/local/bin:/usr/bin:/bin','DOCKER_CONFIG':'/nonexistent'}
BASE_ENV={'PATH':'/usr/local/bin:/usr/bin:/bin','PYTHONDONTWRITEBYTECODE':'1','PYTHONNOUSERSITE':'1','PYTHONOPTIMIZE':'0','HTTP_PROXY':'','HTTPS_PROXY':'','ALL_PROXY':'','http_proxy':'','https_proxy':'','all_proxy':'','LD_PRELOAD':'','LD_AUDIT':'','LD_LIBRARY_PATH':'','OPENSSL_CONF':'/dev/null','OPENSSL_CONF_INCLUDE':'/nonexistent','OPENSSL_MODULES':'/nonexistent','OPENSSL_ENGINES':'/nonexistent'}
LIMITS={'server':(134217728,32),'worker':(536870912,32),'peer':(268435456,32)}
CAPS={'server':(32768,8192),'worker':(131072,16384),'peer':(524288,16384)}
LOCK=threading.Lock();STOP=threading.Event()
CTX={'names':{},'case_start':None,'abort':False,'trigger':None,'kill_attempts':[],'controller_alive':True,'creation':{}}
def birth(pid):
 text=pathlib.Path('/proc/'+str(pid)+'/stat').read_text();return text[text.rfind(')')+2:].split()[19]
def call(args,seconds=3):
 p=subprocess.Popen(DOCKER+args,env=ENV,stdin=subprocess.DEVNULL,stdout=subprocess.PIPE,stderr=subprocess.PIPE)
 buffers={p.stdout:bytearray(),p.stderr:bytearray()};active=set(buffers);end=time.monotonic()+seconds
 for pipe in active:os.set_blocking(pipe.fileno(),False)
 try:
  while active or p.poll() is None:
   remaining=end-time.monotonic()
   if remaining<=0:raise TimeoutError('bounded Docker control call')
   ready,_,_=select.select(list(active),[],[],min(.01,remaining))
   for pipe in ready:
    data=os.read(pipe.fileno(),4096)
    if not data:active.remove(pipe)
    else:buffers[pipe].extend(data);assert len(buffers[pipe])<=65536,'control stream cap'
  return p.wait(timeout=.1),bytes(buffers[p.stdout]),bytes(buffers[p.stderr])
 finally:
  if p.poll() is None:p.kill();p.wait(timeout=1)
def inspect(name):
 code,out,err=call(['inspect',name]);assert code==0,err;return json.loads(out)[0]
def check_abort():
 with LOCK:assert not CTX['abort'],CTX['trigger']
def watch(parent,parent_birth,global_start):
 # Independent of container IO/fixture future and of the wrapper controller.
 # This supervisor has its own session and owns/reaps Docker attach children.
 while not STOP.wait(.01):
  try:alive=birth(parent)==parent_birth
  except (FileNotFoundError,ProcessLookupError):alive=False
  now=time.monotonic()
  with LOCK:
   case_start=CTX['case_start'];trigger=None
   if not alive:trigger='wrapper-controller-death'
   elif now-global_start>=600:trigger='whole-matrix600s-trigger'
   elif case_start is not None and now-case_start>=12:trigger='case12s-trigger'
   if trigger and not CTX['abort']:
    CTX['abort']=True;CTX['controller_alive']=alive;CTX['trigger']={'reason':trigger,'monotonic':now,'case_elapsed':now-case_start if case_start is not None else None};owned=list(CTX['names'].items())
   else:owned=[]
  for name,token in owned:
   record={'name':name,'trigger':trigger,'request_monotonic':time.monotonic()}
   try:
    code,out,err=call(['ps','-a','--filter','name=^/'+name+'$','--format','{{.ID}}'])
    assert code==0,err
    if out.strip():
     obj=inspect(name);assert obj['Config']['Labels'].get('ironleaf.fixture-owner')==token
     if obj['State']['Running']:
      code,out,err=call(['kill',name],2);assert code==0,err;record['kill_acknowledged']=True
     else:record['already_stopped']=True
    else:record['name_absent']=True
   except BaseException as error:record['error']=repr(error)
   finally:
    with LOCK:CTX['kill_attempts'].append(record)
def verify(raw_sha):
 assert __debug__ and sys.flags.optimize==0
 raw=(ROOT/'REVIEW_INPUTS.json').read_bytes();assert hashlib.sha256(raw).hexdigest()==raw_sha
 manifest=json.loads(raw)
 assert manifest['complete'] is True and manifest['target_commit']=='1427b04040af77c35c10e3c016ed60e4127bc0c7'
 for path,info in manifest['files'].items():
  p=pathlib.Path(path);p=p if p.is_absolute() else ROOT.parent/p
  assert p.is_file() and p.stat().st_size==info['bytes'] and hashlib.sha256(p.read_bytes()).hexdigest()==info['sha256'],path
 return manifest
class Actor:
 def __init__(self,role,name):
  check_abort();self.role=role;self.name=name
  self.start=time.monotonic();self.p=subprocess.Popen(DOCKER+['start','--attach',name],env=ENV,stdin=subprocess.DEVNULL,stdout=subprocess.PIPE,stderr=subprocess.PIPE)
  self.buffers={self.p.stdout:bytearray(),self.p.stderr:bytearray()};self.active=set(self.buffers);self.linebuf=bytearray();self.json=[]
  for pipe in self.active:os.set_blocking(pipe.fileno(),False)
 def drain(self,pipe):
  data=os.read(pipe.fileno(),4096)
  if not data:self.active.remove(pipe);return
  self.buffers[pipe].extend(data);cap=CAPS[self.role][0 if pipe is self.p.stdout else 1];assert len(self.buffers[pipe])<=cap,'stream cap '+self.role
  if pipe is self.p.stdout:
   self.linebuf.extend(data)
   while b'\n' in self.linebuf:
    line,_,rest=self.linebuf.partition(b'\n');self.linebuf=bytearray(rest);assert line
    self.json.append(json.loads(line));assert len(self.json)<=2
 def record(self):
  return {'attach_pid':self.p.pid,'attach_exit':self.p.poll(),'attach_reaped':self.p.poll() is not None,'raw_stdout':bytes(self.buffers[self.p.stdout]).decode(errors='replace'),'raw_stderr':bytes(self.buffers[self.p.stderr]).decode(errors='replace'),'observations':self.json,'elapsed_to_collection':time.monotonic()-self.start}
def pump(actors,delay=.01):
 check_abort();owners={pipe:a for a in actors for pipe in a.active}
 ready,_,_=select.select(list(owners),[],[],delay)
 for pipe in ready:owners[pipe].drain(pipe)
 for a in actors:
  if a.p.poll() is not None:assert a.p.returncode==0 and not a.buffers[a.p.stderr],a.record()
def create(role,name,token,case,mounts,network,root_hash,image_id):
 check_abort();memory,pids=LIMITS[role]
 args=['create','--name',name,'--label','ironleaf.fixture-owner='+token,'--label','ironleaf.fixture-role='+role,'--pull=never','--network',network,'--cap-drop','ALL','--security-opt','no-new-privileges','--read-only','--log-driver','none','--user','1000:1000','--pids-limit',str(pids),'--memory',str(memory),'--cpus','1','--ulimit','core=0:0','--ulimit','nofile=128:128','--tmpfs','/tmp:rw,nosuid,nodev,noexec,size=16m,uid=1000,gid=1000']
 controls=dict(BASE_ENV)
 if role=='worker':controls['FIXTURE_ROOT_SHA256']=root_hash
 for key,value in controls.items():args+=['-e',key+'='+value]
 for source,target in mounts.items():args+=['--mount',f'type=bind,src={source},dst={target},readonly']
 with LOCK:CTX['creation'][name]={'attempted':True,'acknowledged':False,'monotonic':time.monotonic()}
 code,out,err=call(args+[IMAGE,'python','/'+role+'.py',case]);assert code==0,err
 with LOCK:CTX['creation'][name]['acknowledged']=True
 obj=inspect(name);h=obj['HostConfig'];c=obj['Config']
 assert obj['Image']==image_id and c['Image']==IMAGE and c['User']=='1000:1000' and c['Cmd']==['python','/'+role+'.py',case]
 assert c['Labels'].get('ironleaf.fixture-owner')==token and c['Labels'].get('ironleaf.fixture-role')==role
 assert h['NetworkMode']==network and h['PidMode']=='' and h['IpcMode']=='private' and not h['Privileged'] and not h['CapAdd'] and not h['Devices']
 assert h['CapDrop']==['ALL'] and 'no-new-privileges' in h['SecurityOpt'] and h['ReadonlyRootfs'] and not h['PortBindings']
 assert h['Memory']==memory and h['NanoCpus']==1000000000 and h['PidsLimit']==pids and h['LogConfig']['Type']=='none'
 assert {v['Name']:(v['Soft'],v['Hard']) for v in h['Ulimits']}=={'core':(0,0),'nofile':(128,128)}
 assert h['Tmpfs']=={'/tmp':'rw,nosuid,nodev,noexec,size=16m,uid=1000,gid=1000'}
 assert len(obj['Mounts'])==len(mounts) and all(not v['RW'] for v in obj['Mounts']) and {v['Source']:v['Destination'] for v in obj['Mounts']}=={str(k):v for k,v in mounts.items()}
 assert all(dict(v.split('=',1) for v in c['Env']).get(k)==v for k,v in controls.items())
 return {'id':obj['Id'],'image_id':obj['Image'],'controls':controls,'mounts':{str(k):v for k,v in mounts.items()},'host_config':h,'host_pid_namespace_mode':h['PidMode']}
def cleanup(names,token,actors,record):
 # Removal is exclusive to this owner, after kill and every attach child's reap.
 errors=[];states={}
 for name in names.values():
  try:
   code,out,err=call(['ps','-a','--filter','name=^/'+name+'$','--format','{{.ID}}']);assert code==0,err
   if not out.strip():
    with LOCK:creation=CTX['creation'].get(name,{})
    assert not creation.get('attempted') or creation.get('acknowledged'),'ambiguous create timeout; absence cannot release ownership'
    states[name]={'absent':True};continue
   obj=inspect(name);assert obj['Config']['Labels'].get('ironleaf.fixture-owner')==token
   if obj['State']['Running']:
    record.setdefault('kill_requests',[]).append({'name':name,'monotonic':time.monotonic()});code,out,err=call(['kill',name],2)
    # Watchdog may concurrently finish killing; inspect stopped state resolves it.
    if code:assert not inspect(name)['State']['Running'],err
   state=inspect(name)['State'];assert not state['Running'];states[name]=state
  except BaseException as error:errors.append({'name':name,'phase':'kill/stopped-inspection','error':repr(error)})
 for actor in actors:
  try:
   if actor.p.poll() is None:
    try:actor.p.wait(timeout=2)
    except subprocess.TimeoutExpired:actor.p.kill();actor.p.wait(timeout=1);record.setdefault('attach_client_forced_reap',[]).append(actor.name)
   assert actor.p.poll() is not None
  except BaseException as error:errors.append({'name':actor.name,'phase':'attach-reap','error':repr(error)})
 # Never remove a domain whose stopped state is unknown, or release capacity.
 if not errors:
  for name in names.values():
   try:
    if not states[name].get('absent'):
     code,out,err=call(['rm','--force',name]);assert code==0,err
    code,out,err=call(['ps','-a','--filter','name=^/'+name+'$','--format','{{.ID}}']);assert code==0 and not out.strip()
   except BaseException as error:errors.append({'name':name,'phase':'remove/absence','error':repr(error)})
 record['stopped_states']=states;record['actors']={a.role:a.record() for a in actors};record['cleanup_errors']=errors;record['cleanup_complete_monotonic']=time.monotonic()
 record['external_capacity_released']=not errors
 if errors:raise RuntimeError('unknown cleanup; domain quarantined; no next case')
 with LOCK:
  for name in names.values():CTX['names'].pop(name,None);CTX['creation'].pop(name,None)
def one(case,run_dir,manifest_sha,image_id):
 verify(manifest_sha);check_abort();token=uuid.uuid4().hex;names={r:'ironleaf-m77-'+token[:12]+'-'+r for r in LIMITS}
 directory=run_dir/case;directory.mkdir(mode=0o700);empty=directory/'empty-certs';empty.mkdir(mode=0o700)
 hosts=directory/'hosts';hosts.write_text('127.0.0.1 localhost\n127.0.0.1 discovery.minecraftservices.com\n127.0.0.1 sessionserver.mojang.com\n');hosts.chmod(0o400)
 record={'case':case,'token':token,'names':names,'external_capacity_released':False,'aggregate_container_memory_limit_bytes':sum(v[0] for v in LIMITS.values()),'aggregate_cpu_limit':3,'aggregate_pid_limit':96,'created':{},'cleanup_trigger':None}
 actors=[]
 # Names/resource ownership registered BEFORE create, and before any actor/PKI.
 with LOCK:
  for name in names.values():CTX['names'][name]=token
 try:
  mounts={ROOT/'server.py':'/server.py',pathlib.Path('/workspace/tooling/openssl-3.5.9'):'/workspace/tooling/openssl-3.5.9'}
  record['created']['server']=create('server',names['server'],token,case,mounts,'none',None,image_id)
  with LOCK:CTX['case_start']=time.monotonic();record['outer_clock_start_monotonic']=CTX['case_start']
  server=Actor('server',names['server']);actors.append(server)
  while not server.json:pump(actors)
  ready=server.json[0];assert ready['ready'] and ready['case']==case
  pem=base64.b64decode(ready['public_ca'],validate=True);assert 0<len(pem)<=65536 and b'PRIVATE KEY' not in pem
  digest=hashlib.sha256(pem).hexdigest();assert digest==ready['root_pem_sha256']
  if case.startswith('tls-') or case=='encrypted-continuation':assert b'BEGIN CERTIFICATE' in pem and ready['normal_port443']
  else:assert not ready['normal_port443'] and ready['fixture_ec_keys']==0
  ca=directory/'ca.pem';ca.write_bytes(pem);ca.chmod(0o400);record['public_CA_sha256']=digest;record['leaf_DER_sha256']=ready['leaf_der_sha256'];record['fixture_EC_keys']=ready['fixture_ec_keys']
  network='container:'+record['created']['server']['id']
  binary=ROOT/('qualified-ignored-receiver' if case=='encrypted-continuation' else 'qualified-worker')
  worker_mounts={ROOT/'worker.py':'/worker.py',binary:'/probe',pathlib.Path('/workspace/tooling/openssl-3.5.9'):'/workspace/tooling/openssl-3.5.9',ca:'/fixture/ca.pem',empty:'/fixture/empty-certs',hosts:'/etc/hosts'}
  record['created']['worker']=create('worker',names['worker'],token,case,worker_mounts,network,digest,image_id)
  worker=Actor('worker',names['worker']);actors.append(worker)
  peer_mounts={ROOT/'peer.py':'/peer.py',ROOT/'reference.py':'/helpers/reference.py',ROOT/'cfb8.py':'/helpers/cfb8.py',ROOT/'cfb8.so':'/helpers/cfb8.so'}
  record['created']['peer']=create('peer',names['peer'],token,case,peer_mounts,network,None,image_id)
  peer=Actor('peer',names['peer']);actors.append(peer)
  while any(a.active or a.p.poll() is None for a in actors):pump(actors)
  for a in actors:
   assert a.p.wait(timeout=.1)==0 and not a.linebuf and not a.buffers[a.p.stderr]
  assert len(server.json)==2 and server.json[1]['threads_reaped'] and server.json[1]['final']['fatal'] is None
  assert len(worker.json)==len(peer.json)==1 and worker.json[0]['exact_assertions_passed'] and peer.json[0]['exact_assertions_passed'] and worker.json[0]['child_reaped']
  assert worker.json[0]['root_public_pem_sha256']==digest
  for name in names.values():state=inspect(name)['State'];assert not state['Running'] and state['ExitCode']==0 and not state['OOMKilled']
  with LOCK:CTX['case_start']=None
  record['work_complete_monotonic']=time.monotonic();record['cleanup_trigger']='normal-completion';record['native_RSA_keys']=worker.json[0]['native_RSA_keys']
 except BaseException as error:
  record['failure']=repr(error)
  with LOCK:record['cleanup_trigger']=CTX['trigger'] or {'reason':'fixture/assertion/control-error','monotonic':time.monotonic()}
  raise
 finally:
  try:cleanup(names,token,actors,record)
  finally:
   with LOCK:record['watchdog_state']={'trigger':CTX['trigger'],'kill_attempts':list(CTX['kill_attempts']),'controller_alive':CTX['controller_alive'],'creation':dict(CTX['creation'])};CTX['case_start']=None
   (directory/'receipt.json').write_text(json.dumps(record,indent=2)+'\n')
 return record
def main():
 assert len(sys.argv)==4
 manifest_sha,parent,parent_birth=sys.argv[1],int(sys.argv[2]),sys.argv[3]
 resource.setrlimit(resource.RLIMIT_CORE,(0,0));resource.setrlimit(resource.RLIMIT_AS,(1073741824,1073741824));resource.setrlimit(resource.RLIMIT_NOFILE,(128,128));resource.setrlimit(resource.RLIMIT_CPU,(30,35))
 verify(manifest_sha);global_start=time.monotonic();guardian=threading.Thread(target=watch,args=(parent,parent_birth,global_start));guardian.start()
 run_dir=ROOT/'runtime'/uuid.uuid4().hex;run_dir.mkdir(mode=0o700,parents=True);records=[]
 try:
  code,out,err=call(['image','inspect',IMAGE]);assert code==0,err;image=json.loads(out)[0];assert IMAGE in image['RepoDigests'];image_id=image['Id']
  for case in CASES:
   record=one(case,run_dir,manifest_sha,image_id);records.append(record);print(json.dumps({'case':case,'passed':True,'all_three_domains_removed':True}),flush=True)
  verify(manifest_sha);check_abort()
  assert len(records)==22 and sum(r['native_RSA_keys'] for r in records)==19 and sum(r['fixture_EC_keys'] for r in records)==27
  (run_dir/'matrix-receipt.json').write_text(json.dumps({'pin':'1427b04040af77c35c10e3c016ed60e4127bc0c7','reviewed_manifest_sha256':manifest_sha,'all22passed':True,'native_RSA_keys':19,'fixture_EC_keys':27,'cases':records,'elapsed_start_to_final_cleanup':time.monotonic()-global_start,'bounds':'600s matrix trigger,12s case trigger; cleanup completion measured separately; unknown cleanup quarantines/stops'},indent=2)+'\n')
  print(json.dumps({'all22passed':True,'native_RSA_keys':19,'fixture_EC_keys':27,'receipt':str(run_dir/'matrix-receipt.json')}),flush=True)
 finally:
  STOP.set();guardian.join(timeout=50)
  if guardian.is_alive():raise RuntimeError('watchdog not reaped; no capacity release claim')
  with LOCK:assert not CTX['names'],'unreleased domain names'
if __name__=='__main__':main()
