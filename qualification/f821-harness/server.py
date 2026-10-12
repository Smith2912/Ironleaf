# Original closed fixed-host TLS fixture. PREPARED ONLY; not executed.
import base64,hashlib,json,os,pathlib,resource,socket,ssl,subprocess,sys,threading,time,urllib.parse
CASE=sys.argv[1];TLS=CASE.startswith('tls-') or CASE=='encrypted-continuation' or CASE.startswith('replacement-')
START=time.monotonic();STOP=threading.Event();LOCK=threading.Lock()
STATE={'case':CASE,'http':[],'sni':[],'tls_failures':0,'accepts':0,'expected_hash':None,'release':False,'fatal':None}
def emit(value):
 raw=json.dumps(value,separators=(',',':'));assert len(raw)<=16384;print(raw,flush=True)
def control():
 try:
  with socket.socket() as l:
   l.bind(('127.0.0.1',25478));l.listen(4);l.settimeout(.05)
   while not STOP.is_set():
    try:c,_=l.accept()
    except socket.timeout:continue
    with c:
     c.settimeout(.5);data=bytearray()
     while b'\n' not in data:
      b=c.recv(512);assert b;data.extend(b);assert len(data)<=2048
     request=json.loads(data);assert request['op'] in ('expect','state','release','stop')
     with LOCK:
      if request['op']=='expect':
       digest=request['hash'];assert isinstance(digest,str) and len(digest)<=41 and digest.startswith('-') and all(x in '-0123456789abcdef' for x in digest)
       assert STATE['expected_hash'] is None;STATE['expected_hash']=digest
      elif request['op']=='release':STATE['release']=True
      elif request['op']=='stop':STOP.set()
      result={k:v for k,v in STATE.items()}
     payload=json.dumps(result).encode();assert len(payload)<=8192;c.sendall(payload+b'\n')
 except BaseException as e:
  with LOCK:
   if STATE['fatal'] is None:STATE['fatal']='control '+type(e).__name__+': '+str(e)[:256]
  STOP.set()
def ossl(args):
 p=subprocess.run(['/workspace/tooling/openssl-3.5.9/bin/openssl']+args,capture_output=True,timeout=3,env={'PATH':'/usr/bin:/bin','OPENSSL_CONF':'/dev/null','LD_PRELOAD':'','LD_AUDIT':'','LD_LIBRARY_PATH':''})
 assert p.returncode==0 and len(p.stdout)<=65536 and len(p.stderr)<=8192,'certificate preparation failed'
def serve(listener,context):
 count=0
 while not STOP.is_set():
  try:raw,_=listener.accept()
  except socket.timeout:continue
  count+=1;assert count<=3,'connection cap'
  with LOCK:STATE['accepts']=count
  raw.settimeout(2)
  try:
   with LOCK:sni_start=len(STATE['sni'])
   with context.wrap_socket(raw,server_side=True) as tls:
    with LOCK:
     connection_snis=STATE['sni'][sni_start:]
     assert connection_snis and len(connection_snis)<=4 and len(set(connection_snis))==1
     connection_sni=connection_snis[0]
    head=bytearray()
    while b'\r\n\r\n' not in head:
     b=tls.recv(1024);assert b;head.extend(b);assert len(head)<=8192
    assert head.endswith(b'\r\n\r\n'),'request body/residue'
    lines=bytes(head).split(b'\r\n');method,target,version=lines[0].decode('ascii').split(' ')
    headers={}
    for line in lines[1:-2]:
     k,v=line.split(b':',1);k=k.lower();assert k not in headers;headers[k]=v.strip().decode('ascii')
    assert method=='GET' and version=='HTTP/1.1' and b'authorization' not in headers and b'proxy-authorization' not in headers and headers.get(b'accept-encoding')=='identity'
    with LOCK:
     ordinal=len(STATE['http']);expected=STATE['expected_hash'];assert ordinal<2
     host=headers.get(b'host');assert host==('discovery.minecraftservices.com' if ordinal==0 else 'sessionserver.mojang.com')
     assert connection_sni==host
     if ordinal==0:assert target=='/minecraft/client'
     else:
      assert expected is not None
      assert target=='/session/minecraft/hasJoined?'+urllib.parse.urlencode({'username':'Fixture77','serverId':expected})
     STATE['http'].append({'method':method,'host':host,'sni':connection_sni,'sni_callbacks':len(connection_snis),'target':target,'bytes':len(head)})
    if ordinal==0:
     document={'environment':'prod','product':'minecraft','discovery':{'product':'minecraft',**{k:{'endpoints':{}} for k in ('authentication','session','player','profiles','telemetry')}}}
     document['discovery']['session']['endpoints']['verify']={'uri':'https://sessionserver.mojang.com/session/minecraft/hasJoined','validUris':[]}
     body=json.dumps(document,separators=(',',':')).encode()
    else:
     body=json.dumps({'id':'00000000000000000000000000000001','name':'Other77' if CASE=='tls-name-mismatch' else 'Fixture77','properties':[],'profileActions':[]},separators=(',',':')).encode()
     if CASE=='tls-bad-uuid':body=b'{"id":"broken","name":"Fixture77"}'
     if CASE=='tls-malformed-body':body=b'{'
     if CASE in ('tls-cancel','tls-deadline','tls-future-drop','tls-eof-await'):
      while not STOP.is_set():
       with LOCK:release=STATE['release']
       if release:break
       assert time.monotonic()-START<11,'held response cap';time.sleep(.005)
      if STOP.is_set():continue
    assert len(body)<=4096
    status=b'307 Temporary Redirect' if CASE=='tls-redirect' else b'200 OK'
    extra=b'Location: https://sessionserver.mojang.com/redirect-sentinel\r\n' if CASE=='tls-redirect' else b''
    response=b'HTTP/1.1 '+status+b'\r\nContent-Type: application/json\r\nContent-Length: '+str(len(body)).encode()+b'\r\nConnection: close\r\n'+extra+b'\r\n'+body
    tls.sendall(response)
  except ssl.SSLError:
   with LOCK:STATE['tls_failures']+=1
  except (BrokenPipeError,ConnectionResetError):
   # A cancelled/dropped closed fixture may close its held HTTP connection.
   assert CASE in ('tls-cancel','tls-deadline','tls-future-drop')
  except BaseException as e:
   with LOCK:STATE['fatal']=type(e).__name__+': '+str(e)[:256]
   STOP.set();raise
def main():
 resource.setrlimit(resource.RLIMIT_CORE,(0,0));resource.setrlimit(resource.RLIMIT_CPU,(4,5));resource.setrlimit(resource.RLIMIT_NOFILE,(64,64));resource.setrlimit(resource.RLIMIT_AS,(536870912,536870912))
 assert os.listdir('/sys/class/net')==['lo']
 public=b'Fixture only: TLS client must never initialize in non-TLS cases\n';root_hash=hashlib.sha256(public).hexdigest();leaf_hash=None;listener=None;context=None
 if TLS:
  p=pathlib.Path('/tmp/pki');p.mkdir(mode=0o700)
  ossl(['req','-x509','-newkey','ec','-pkeyopt','ec_paramgen_curve:P-256','-nodes','-keyout',str(p/'ca.key'),'-out',str(p/'ca.pem'),'-days','1','-subj','/CN=M77 fixture CA','-addext','basicConstraints=critical,CA:TRUE','-addext','keyUsage=critical,keyCertSign,cRLSign'])
  ossl(['req','-new','-newkey','ec','-pkeyopt','ec_paramgen_curve:P-256','-nodes','-keyout',str(p/'leaf.key'),'-out',str(p/'leaf.csr'),'-subj','/CN=M77 fixture server'])
  sans='DNS:wrong.fixture.invalid' if CASE=='tls-wrong-san' else 'DNS:discovery.minecraftservices.com,DNS:sessionserver.mojang.com'
  (p/'ext').write_text('basicConstraints=critical,CA:FALSE\nkeyUsage=critical,digitalSignature\nextendedKeyUsage=serverAuth\nsubjectAltName='+sans+'\n')
  ossl(['x509','-req','-in',str(p/'leaf.csr'),'-CA',str(p/'ca.pem'),'-CAkey',str(p/'ca.key'),'-CAcreateserial','-out',str(p/'leaf.pem'),'-days','1','-extfile',str(p/'ext')])
  trust=p/'ca.pem'
  if CASE=='tls-unknown-ca':
   ossl(['req','-x509','-newkey','ec','-pkeyopt','ec_paramgen_curve:P-256','-nodes','-keyout',str(p/'unknown.key'),'-out',str(p/'unknown.pem'),'-days','1','-subj','/CN=M77 unrelated CA','-addext','basicConstraints=critical,CA:TRUE']);trust=p/'unknown.pem'
  public=trust.read_bytes();assert b'PRIVATE KEY' not in public;root_hash=hashlib.sha256(public).hexdigest();leaf_hash=hashlib.sha256(ssl.PEM_cert_to_DER_cert((p/'leaf.pem').read_text())).hexdigest()
  context=ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER);context.load_cert_chain(str(p/'leaf.pem'),str(p/'leaf.key'));context.set_alpn_protocols(['http/1.1'])
  def sni(_sock,name,_ctx):
   assert name in ('discovery.minecraftservices.com','sessionserver.mojang.com')
   with LOCK:
    assert len(STATE['sni'])<12
    STATE['sni'].append(name)
  context.set_servername_callback(sni)
  listener=socket.socket();listener.bind(('127.0.0.1',443));listener.listen(2);listener.settimeout(.05)
  # Unavailable normal443 raises; no alternate port/capability/sysctl fallback.
 ctl=threading.Thread(target=control);ctl.start()
 thread=threading.Thread(target=serve,args=(listener,context)) if TLS else None
 if thread:thread.start()
 emit({'ready':True,'case':CASE,'public_ca':base64.b64encode(public).decode() if public else None,'root_pem_sha256':root_hash,'leaf_der_sha256':leaf_hash,'normal_port443':TLS,'fixture_ec_keys':3 if CASE=='tls-unknown-ca' else 2 if TLS else 0})
 while not STOP.is_set():assert time.monotonic()-START<12;time.sleep(.005)
 ctl.join(timeout=1);assert not ctl.is_alive()
 if thread:thread.join(timeout=1);assert not thread.is_alive();listener.close()
 assert STATE['fatal'] is None,STATE['fatal'];emit({'final':STATE,'threads_reaped':True})
if __name__=='__main__':main()
