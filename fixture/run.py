# Review-hash bound wrapper. The separately session-owned supervisor survives
# wrapper death, monitors it, terminates/reaps its actual actors, and stops work.
import argparse,hashlib,json,os,pathlib,select,subprocess,time
ROOT=pathlib.Path(__file__).resolve().parent
def main():
 parser=argparse.ArgumentParser();parser.add_argument('--reviewed-manifest-sha256',required=True);args=parser.parse_args()
 digest=args.reviewed_manifest_sha256;assert len(digest)==64 and all(v in '0123456789abcdef' for v in digest)
 raw=(ROOT/'REVIEW_INPUTS.json').read_bytes();assert hashlib.sha256(raw).hexdigest()==digest
 manifest=json.loads(raw);assert manifest['complete'] is True and manifest['target_commit']=='1427b04040af77c35c10e3c016ed60e4127bc0c7'
 for path,info in manifest['files'].items():
  p=pathlib.Path(path);p=p if p.is_absolute() else ROOT.parent/p
  assert p.stat().st_size==info['bytes'] and hashlib.sha256(p.read_bytes()).hexdigest()==info['sha256'],path
 parent=os.getpid();text=pathlib.Path(f'/proc/{parent}/stat').read_text();birth=text[text.rfind(')')+2:].split()[19]
 child=subprocess.Popen(['python3',str(ROOT/'supervisor.py'),digest,str(parent),birth],start_new_session=True,env={'PATH':'/usr/local/bin:/usr/bin:/bin','PYTHONOPTIMIZE':'0','PYTHONDONTWRITEBYTECODE':'1'},stdout=subprocess.PIPE,stderr=subprocess.PIPE)
 buffers={child.stdout:bytearray(),child.stderr:bytearray()};active=set(buffers);end=time.monotonic()+660
 for pipe in active:os.set_blocking(pipe.fileno(),False)
 # On controller failure, do NOT kill the external owner: it independently sees
 # this process death and remains responsible for cleanup. No alternate launch.
 while active or child.poll() is None:
  remaining=end-time.monotonic()
  if remaining<=0:raise TimeoutError('wrapper collection bound; supervisor retains ownership')
  ready,_,_=select.select(list(active),[],[],min(.05,remaining))
  for pipe in ready:
   data=os.read(pipe.fileno(),4096)
   if not data:active.remove(pipe)
   else:
    buffers[pipe].extend(data);assert len(buffers[pipe])<=131072,'wrapper output cap'
    if pipe is child.stdout:os.write(1,data)
 code=child.wait(timeout=.1)
 if code:raise RuntimeError(bytes(buffers[child.stderr]).decode(errors='replace'))
 assert not buffers[child.stderr]
if __name__=='__main__':main()
