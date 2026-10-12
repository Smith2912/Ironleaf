# Original finite synthetic receiver peer; no game/reference/account code.
import base64,hashlib,json,os,resource,socket,struct,sys,time
sys.path.insert(0,'/helpers')
from reference import parse_public_der,synthetic_encrypt,signed_sha1
from cfb8 import CFB8,known_answers
CASE=sys.argv[1];START=time.monotonic();END=START+10
IDS=[0x32,0x0a,0x41,0x6b,0x49,0x2c,0x73,0x63,0x27,0x82,0x83,0x60,0x12,0x0c,0x2e,0x0b]
def vi(n):
 assert 0<=n<=262144;r=bytearray()
 while True:
  b=n&127;n>>=7;r.append(b|(128 if n else 0))
  if not n:return bytes(r)
def integer(data,pos=0):
 n=0;start=pos
 for shift in (0,7,14,21,28):
  if pos==len(data):return None
  b=data[pos];pos+=1;n|=(b&127)<<shift
  if not b&128:
   assert n<=262144 and data[start:pos]==vi(n);return n,pos
 raise AssertionError('noncanonical varint')
def string(value):value=value.encode();return vi(len(value))+value
def packet(identity,payload):body=vi(identity)+payload;return vi(len(body))+body
def array(data,pos):
 value=integer(data,pos);assert value;n,pos=value;assert pos+n<=len(data);return data[pos:pos+n],pos+n
def connect(port):
 for _ in range(1000):
  assert time.monotonic()<END
  try:s=socket.create_connection(('127.0.0.1',port),.05);s.settimeout(.5);return s
  except (ConnectionRefusedError,socket.timeout):time.sleep(.005)
 raise AssertionError('connect loop cap')
def control(op,**values):
 with connect(25478) as s:
  s.sendall(json.dumps({'op':op,**values}).encode()+b'\n');data=bytearray()
  while b'\n' not in data:
   b=s.recv(2048);assert b;data.extend(b);assert len(data)<=8192
  result=json.loads(data);assert result['fatal'] is None;return result
def wait_verify():
 for _ in range(1000):
  state=control('state')
  if len(state['http'])==2:return state
  time.sleep(.005)
 raise AssertionError('verify never observed')
def line(s):
 data=bytearray()
 while not data.endswith(b'\n'):
  assert time.monotonic()<END
  try:b=s.recv(1)
  except socket.timeout:continue
  assert b;data.extend(b);assert len(data)<=128
 return data[:-1].decode()
def eof(s):
 for _ in range(100):
  try:b=s.recv(4096)
  except socket.timeout:assert time.monotonic()<END;continue
  assert b==b'',('unexpected bytes before EOF',len(b));return
 raise AssertionError('EOF cap')
class Frames:
 def __init__(self,s):self.s=s;self.buf=bytearray();self.cipher=None;self.bytes=0;self.records=[];self.wire_digest=hashlib.sha256();self.wire=bytearray()
 def read(self):
  for _ in range(1000):
   length=integer(self.buf)
   if length:
    n,pos=length;assert n>=1
    if len(self.buf)>=pos+n:
     body=bytes(self.buf[pos:pos+n]);del self.buf[:pos+n];value=integer(body);assert value;identity,at=value
     payload=body[at:];self.records.append({'id':identity,'payload_bytes':len(payload),'payload_sha256':hashlib.sha256(payload).hexdigest()});assert len(self.records)<=64
     return identity,payload
   assert time.monotonic()<END
   try:b=self.s.recv(4096)
   except socket.timeout:continue
   assert b,'EOF in frame';self.bytes+=len(b);assert self.bytes<=262144;self.wire_digest.update(b);self.wire.extend(b);self.buf.extend(self.cipher.update(b) if self.cipher else b);assert len(self.buf)<=262149
  raise AssertionError('frame loop cap')
def bootstrap(frames):
 for expected in IDS:
  identity,p=frames.read();assert identity==expected
  if identity==0x49:
   value=integer(p);assert value;teleport,at=value;assert teleport==1 and len(p)-at==60
   x,y,z,dx,dy,dz,yaw,pitch,flags=struct.unpack('>6d2fi',p[at:]);assert (x,y,z)==(8.,1.,8.) and (dx,dy,dz)==(0.,0.,0.) and yaw==pitch==0 and flags==0
  if identity==0x27:assert p==bytes([13,0,0,0,0])
  if identity==0x0c:assert p==b''
  if identity==0x0b:assert p==b'\1'
  # Every payload is fully bounded and hashed; unimplemented payload semantics
  # remain opaque, not advertised as independent field/client compatibility.
def configuration(frames,send):
 offer=b'\1\x09minecraft\x04core\x0426.3'
 identity,p=frames.read();assert (identity,p)==(15,offer);send(packet(7,offer))
 registries=[];entries=0;empty=0
 for _ in range(32):
  identity,p=frames.read();assert identity==7
  registry,at=array(p,0);registry=registry.decode('ascii');assert registry.startswith('minecraft:') and registry not in registries
  value=integer(p,at);assert value;count,at=value;names=[]
  for _ in range(count):
   name,at=array(p,at);name=name.decode('ascii');assert name.startswith('minecraft:') and name not in names and at<len(p) and p[at]==0
   names.append(name);at+=1
  assert at==len(p);registries.append(registry);entries+=count;empty+=count==0
 assert entries==45 and empty==14
 identity,p=frames.read();assert identity==14
 value=integer(p);assert value;groups,at=value;decoded=[]
 for _ in range(groups):
  registry,at=array(p,at);registry=registry.decode('ascii');value=integer(p,at);assert value;count,at=value;tags=[]
  for _ in range(count):
   name,at=array(p,at);name=name.decode('ascii');value=integer(p,at);assert value;members,at=value;ids=[]
   for _ in range(members):value=integer(p,at);assert value;member,at=value;ids.append(member)
   tags.append((name,ids))
  decoded.append((registry,tags))
 assert at==len(p) and decoded==[
  ('minecraft:timeline',[('minecraft:in_overworld',[0,1,2,3]),('minecraft:universal',[3])]),
  ('minecraft:block',[('minecraft:infiniburn_overworld',[334,729])])]
 identity,p=frames.read();assert (identity,p)==(3,b'');send(packet(3,b''))
 return {'offer':'minecraft:core@26.3','registries':32,'entries':entries,'empty_registries':empty,'tag_groups':2,'tags':3,'tag_members':7}
def play_ready(send):
 data=packet(0x0b,struct.pack('>f',1))+packet(0x2c,b'')
 data+=packet(0,vi(1)+struct.pack('>3d2f',8.,1.,8.,0.,0.));send(data)
def actions(send):
 play_ready(send)
 send(packet(0x1e,struct.pack('>3dB',8.5,1.,8.,0))+packet(0x21,b'\0'))
def health(frames):
 for _ in range(16):
  identity,p=frames.read()
  if identity==0x6a:assert p==struct.pack('>f',20)+vi(20)+struct.pack('>f',5);return
  assert identity in (0x04,0x49),'unexpected model output'
 raise AssertionError('health not decoded')
def finished(frames):
 identity,p=frames.read();assert identity==2;uuid=p[:16];name,at=array(p,16);count=integer(p,at);assert count;props,at=count
 session_nonce=p[at:]
 assert uuid==bytes(15)+b'\1' and uuid!=bytes([0x44])*16 and name==b'Fixture77' and props==0
 assert len(session_nonce)==16 and session_nonce not in (bytes(16),uuid,bytes([0x44])*16,bytes([0x77])*16)
 return hashlib.sha256(session_nonce).hexdigest()
def final_disconnect(frames):
 identity,p=frames.read();assert identity==0x20 and p==b'\x08\x00\x19Private playtest finished'
def answer_keepalive(frames,send):
 for _ in range(16):
  identity,p=frames.read()
  if identity==0x2d:
   assert len(p)==8;send(packet(0x1c,p));return
  assert identity in (0x04,0x49),'unexpected pre-keepalive output'
 raise AssertionError('keepalive not decoded')
def main():
 resource.setrlimit(resource.RLIMIT_CORE,(0,0));resource.setrlimit(resource.RLIMIT_CPU,(4,5));resource.setrlimit(resource.RLIMIT_NOFILE,(64,64));resource.setrlimit(resource.RLIMIT_AS,(536870912,536870912))
 assert os.listdir('/sys/class/net')==['lo'];known_answers();ctl=None;s=None;encrypt=None;decrypt=None
 receipt={'case':CASE,'native_generated_keys':0,'authority':'synthetic unauthenticated peer only','semantic_scope':'all canonical frame boundaries/IDs/payload hashes; explicit config/Finished/loading/teleport/health checks; other bootstrap payload fields opaque'}
 try:
  if CASE!='encrypted-continuation' or CASE.startswith('replacement-'):ctl=connect(25479)
  s=connect(25477);s.setsockopt(socket.SOL_SOCKET,socket.SO_RCVBUF,1024);frames=Frames(s)
  if CASE.startswith('diag-'):
   if CASE=='diag-full':configuration(frames,s.sendall);bootstrap(frames);actions(s.sendall);health(frames);s.shutdown(socket.SHUT_WR);eof(s);assert line(ctl)=='passed'
   elif CASE=='diag-early-ack':
    assert frames.read()==(15,b'\0')
    # Varied segmentation: first byte incomplete, then one coalesced remainder
    # crosses selected-packs/new-output boundary and MUST be EarlyInput.
    s.sendall(b'\2');time.sleep(.02);s.sendall(b'\7\0\1\3');assert line(ctl)=='early-input';assert line(ctl)=='passed';eof(s)
   else:
    configuration(frames,s.sendall)
    # Do not read bootstrap; require genuine kernel Pending before RST.
    assert line(ctl)=='actual-pending-output'
    s.setsockopt(socket.SOL_SOCKET,socket.SO_LINGER,struct.pack('ii',1,0));s.close();s=None;assert line(ctl)=='passed'
  else:
   intro=packet(0,vi(777)+string('fixture.invalid')+struct.pack('>H',25477)+vi(2))+packet(0,string('Fixture77')+bytes([0x44])*16)
   s.sendall(intro[:1]);time.sleep(.01);s.sendall(intro[1:]);identity,p=frames.read();assert identity==1
   sid,at=array(p,0);der,at=array(p,at);challenge,at=array(p,at);assert sid==b'' and len(challenge)==4 and p[at:]==b'\1' and not frames.buf
   n,e=parse_public_der(der,1024);receipt['request_der_sha256']=hashlib.sha256(der).hexdigest()
   if CASE in ('tcp-no-key','tcp-eof-before-key'):
    assert line(ctl)=='request-drained'
    if CASE=='tcp-no-key':ctl.sendall(b'N')
    else:s.shutdown(socket.SHUT_WR);ctl.sendall(b'X')
    assert line(ctl)=='passed';eof(s)
   elif CASE=='tcp-malformed-key':s.sendall(b'\2\x63\0');assert line(ctl)=='passed';eof(s)
   elif CASE=='tcp-rejected-pair':s.sendall(packet(1,vi(128)+bytes(128)+vi(128)+bytes([1])*128));assert line(ctl)=='passed';eof(s)
   else:
    for i in range(64):
     secret=bytes([23+i])*16;digest=signed_sha1(secret,der).decode()
     if digest.startswith('-'):break
    else:raise AssertionError('bounded negative digest selection')
    encrypt=CFB8(secret,secret,True);decrypt=CFB8(secret,secret,False)
    key=packet(1,vi(128)+synthetic_encrypt(secret,n,e,128)+vi(128)+synthetic_encrypt(challenge,n,e,128))
    tail=b''
    if CASE=='tcp-tail-refusal':
     plain=bytes((i*13)%256 for i in range(5000));tail=encrypt.update(plain[:4096])+encrypt.update(plain[4096:])
    if CASE.startswith('tls-') or CASE=='encrypted-continuation' or CASE.startswith('replacement-'):control('expect',hash=digest)
    s.sendall(key[:1]);time.sleep(.01);s.sendall(key[1:]+tail);frames.cipher=decrypt;receipt['independently_derived_server_id']=digest
    if CASE.startswith('replacement-'):
     receipt['listener_session_nonce_sha256']=finished(frames)
     def send(data):s.sendall(encrypt.update(data))
     if CASE=='replacement-early-input':
      send(b'\1\3'+packet(3,b''));assert line(ctl)=='replacement-complete';eof(s)
     elif CASE=='replacement-pending-output':
      send(b'\1\3');receipt['configuration']=configuration(frames,send);assert line(ctl)=='actual-pending-output'
      s.setsockopt(socket.SOL_SOCKET,socket.SO_LINGER,struct.pack('ii',1,0));s.close();s=None
      assert line(ctl)=='replacement-complete'
     elif CASE=='replacement-full':
      send(b'\1\3');receipt['configuration']=configuration(frames,send);bootstrap(frames);play_ready(send);answer_keepalive(frames,send);final_disconnect(frames);eof(s);assert line(ctl)=='replacement-complete'
     elif CASE=='replacement-encrypted-continuation':
      send(b'\1\3');receipt['configuration']=configuration(frames,send);bootstrap(frames);actions(send);health(frames);final_disconnect(frames);eof(s);assert line(ctl)=='replacement-complete'
     else:raise AssertionError('unknown replacement case')
     receipt['same_cipher_finished_config_bootstrap_model']=CASE!='replacement-early-input'
     receipt['terminal_checkpoint_reported']=True
    elif CASE=='encrypted-continuation':
     receipt['listener_session_nonce_sha256']=finished(frames)
     def send(data):s.sendall(encrypt.update(data))
     send(b'\1\3');receipt['configuration']=configuration(frames,send);bootstrap(frames);actions(send);health(frames);s.shutdown(socket.SHUT_WR);eof(s)
     receipt['same_cipher_finished_config_bootstrap_model']=True
    else:
     assert line(ctl)=='cipher-ready'
     if CASE=='tcp-tail-refusal':
      text=b'{"text":"Authentication unavailable"}';assert frames.read()==(0,vi(len(text))+text);assert line(ctl)=='passed';eof(s);receipt['independent_refusal']=True
     elif CASE=='tcp-eof-after-cipher':s.shutdown(socket.SHUT_WR);ctl.sendall(b'X');assert line(ctl)=='passed';eof(s)
     else:
      ctl.sendall(b'B')
      if CASE in ('tls-cancel','tls-future-drop','tls-eof-await'):wait_verify()
      if CASE=='tls-cancel':ctl.sendall(b'C');assert line(ctl)=='error-Service'
      elif CASE=='tls-deadline':wait_verify();assert line(ctl)=='error-Service'
      elif CASE=='tls-future-drop':ctl.sendall(b'D');assert line(ctl)=='future-dropped'
      elif CASE=='tls-eof-await':
       s.shutdown(socket.SHUT_WR);ctl.sendall(b'E');assert line(ctl)=='deferred-await';control('release');assert line(ctl)=='held-result';ctl.sendall(b'R');receipt['EOF_detection']='deferred during await; eventual close on result drop'
      elif CASE in ('tls-valid-drop','tls-eof-held'):
       assert line(ctl)=='held-result'
       if CASE=='tls-eof-held':s.shutdown(socket.SHUT_WR);ctl.sendall(b'H');assert line(ctl)=='deferred-held';receipt['EOF_detection']='deferred while result held; eventual close on drop'
       ctl.sendall(b'R')
      else:assert line(ctl)=='error-Service'
      assert line(ctl)=='passed';eof(s)
  state=control('state')
  expected=0 if CASE in ('tls-wrong-san','tls-unknown-ca') or not (CASE.startswith('tls-') or CASE=='encrypted-continuation' or CASE.startswith('replacement-')) else 1 if CASE=='tls-redirect' else 2
  assert len(state['http'])==expected
  if CASE in ('tls-wrong-san','tls-unknown-ca'):assert state['tls_failures']==1 and state['accepts']==1
  if expected:
   pairs=[(item['host'],item['sni']) for item in state['http']]
   wanted=[('discovery.minecraftservices.com','discovery.minecraftservices.com')]
   if expected==2:wanted.append(('sessionserver.mojang.com','sessionserver.mojang.com'))
   assert pairs==wanted
  assert not frames.buf
  receipt.update(exact_assertions_passed=True,frames=frames.records,wire_bytes_received=frames.bytes,wire_sha256=frames.wire_digest.hexdigest(),received_wire_base64=base64.b64encode(frames.wire).decode(),http=state['http'],sni=state['sni'],tls_failures=state['tls_failures'],elapsed_seconds=time.monotonic()-START,peer_encrypt_bytes=encrypt.bytes if encrypt else 0,peer_encrypt_calls=encrypt.calls if encrypt else 0,peer_decrypt_bytes=decrypt.bytes if decrypt else 0,peer_decrypt_calls=decrypt.calls if decrypt else 0)
  control('stop');print(json.dumps(receipt),flush=True)
 finally:
  if s:s.close()
  if ctl:ctl.close()
if __name__=='__main__':main()
