# Original worker-local observer; cannot see server PID/mount namespace/private key.
import hashlib,json,os,pathlib,resource,select,subprocess,sys,time
CASE=sys.argv[1];SUCCESS=CASE=='encrypted-continuation'
CRYPTO='/workspace/tooling/openssl-3.5.9/lib/libcrypto.so.3'
EXPECTED={CRYPTO:'9761787211f072a53ca6477f71a2d9ba9813456208b4f785983f74b82e8db906','/usr/lib/x86_64-linux-gnu/libc.so.6':'9792e3cbb541c8f44c7acf5f14f4022ea62998ecc787d326bed4d8b6547dfd92','/usr/lib/x86_64-linux-gnu/libgcc_s.so.1':'30c61ab012a4241bed033725a09b61f5fdd3bb7df95ee852d0b096520524c7af','/usr/lib/x86_64-linux-gnu/ld-linux-x86-64.so.2':'c8438e4fde1934e61c88311633f00949ff645d5c04cdb8671fa3d78164d2f307'}
def maps(pid):
 result={}
 for line in pathlib.Path(f'/proc/{pid}/maps').read_text().splitlines():
  fields=line.split(maxsplit=5)
  if len(fields)==6 and fields[5].startswith('/') and '.so' in fields[5]:
   p=pathlib.Path(fields[5]);result[str(p)]=hashlib.sha256(p.read_bytes()).hexdigest()
 assert result==EXPECTED,('unexpected map',result)
 status=pathlib.Path(f'/proc/{pid}/status').read_text();assert 'NoNewPrivs:\t1' in status and 'Seccomp:\t2' in status
 return result
def limits():
 resource.setrlimit(resource.RLIMIT_CORE,(0,0));resource.setrlimit(resource.RLIMIT_CPU,(4,5));resource.setrlimit(resource.RLIMIT_AS,(2147483648,2147483648));resource.setrlimit(resource.RLIMIT_NOFILE,(128,128));resource.setrlimit(resource.RLIMIT_FSIZE,(4194304,4194304))
def main():
 assert __debug__ and sys.flags.optimize==0 and os.listdir('/sys/class/net')==['lo']
 assert not pathlib.Path('/tmp/pki').exists() and not pathlib.Path('/proc/1/root/tmp/pki').exists()
 env={'PATH':'/usr/bin:/bin','LD_LIBRARY_PATH':'','LD_PRELOAD':'','LD_AUDIT':'','OPENSSL_CONF':'/dev/null','OPENSSL_CONF_INCLUDE':'/nonexistent','OPENSSL_MODULES':'/nonexistent','OPENSSL_ENGINES':'/nonexistent','HTTP_PROXY':'','HTTPS_PROXY':'','ALL_PROXY':'','http_proxy':'','https_proxy':'','all_proxy':'','SSL_CERT_FILE':'/fixture/ca.pem','SSL_CERT_DIR':'/fixture/empty-certs','IRONLEAF_M77_CLOSED_FIXTURE':'qualified-receiver'}
 root=pathlib.Path('/fixture/ca.pem').read_bytes();assert len(root)<=65536 and b'PRIVATE KEY' not in root and not list(pathlib.Path('/fixture/empty-certs').iterdir())
 root_hash=hashlib.sha256(root).hexdigest();assert root_hash==os.environ['FIXTURE_ROOT_SHA256']
 args=['/probe','handoff::receiver::actual_closed_loopback_pipeline','--ignored','--exact','--test-threads=1','--nocapture'] if SUCCESS else ['/probe',CASE]
 start=time.monotonic();child=subprocess.Popen(args,stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=subprocess.PIPE,env=env,preexec_fn=limits)
 buffers={child.stdout:bytearray(),child.stderr:bytearray()};active=set(buffers)
 for p in active:os.set_blocking(p.fileno(),False)
 marker_buffer=bytearray();observations=[];passed=False
 try:
  while active or child.poll() is None:
   remaining=10.5-(time.monotonic()-start);assert remaining>0,'worker-local trigger'
   ready,_,_=select.select(list(active),[],[],min(.005,remaining))
   for p in ready:
    data=os.read(p.fileno(),4096)
    if not data:active.remove(p);continue
    buffers[p].extend(data);assert len(buffers[p])<=(98304 if p is child.stdout else 8192),'stream cap'
    if p is child.stdout and not SUCCESS:
     marker_buffer.extend(data)
     while b'\n' in marker_buffer:
      line,_,rest=marker_buffer.partition(b'\n');marker_buffer=bytearray(rest)
      if line in (b'MARK native-before',b'MARK native-created',b'MARK passed'):
       observations.append({'phase':line.decode(),'mapped_sha256':maps(child.pid),'seconds':time.monotonic()-start})
       child.stdin.write(b'\0');child.stdin.flush()
       if line==b'MARK passed':passed=True
   if SUCCESS and not observations:
    try:
     if pathlib.Path(f'/proc/{child.pid}/exe').resolve()==pathlib.Path('/probe'):observations.append({'phase':'first-observed-after-exec; not guaranteed before NativeLogin','mapped_sha256':maps(child.pid),'seconds':time.monotonic()-start})
    except FileNotFoundError:pass
  code=child.wait(timeout=.1);assert code==0 and not buffers[child.stderr],(code,bytes(buffers[child.stderr]))
  output=bytes(buffers[child.stdout]).decode()
  if SUCCESS:assert '1 passed; 0 failed' in output and 'model movement and scheduled output drained; peer EOF observed' in output and observations
  else:assert passed
  assert hashlib.sha256(pathlib.Path(CRYPTO).read_bytes()).hexdigest()==EXPECTED[CRYPTO]
  print(json.dumps({'case':CASE,'argv':args,'exit':code,'child_reaped':True,'exact_assertions_passed':True,'root_public_pem_sha256':root_hash,'environment_before_exec':env,'mapping_observations':observations,'raw_stdout':output,'raw_stderr':bytes(buffers[child.stderr]).decode(),'elapsed_seconds':time.monotonic()-start,'native_RSA_keys':0 if CASE.startswith('diag-') else 1,'private_key_view':'server private tmpfs/PID namespace never mounted/shared; /tmp/pki and PID1 root equivalent absent'}),flush=True)
 finally:
  if child.poll() is None:child.kill();child.wait(timeout=1)
if __name__=='__main__':main()
