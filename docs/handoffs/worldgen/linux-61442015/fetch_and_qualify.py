import os,pathlib,subprocess,time,json,hashlib,signal,datetime
root=pathlib.Path('/workspace/g2-qualification-61442015');repo=pathlib.Path('/workspace/Ironleaf-g2-qualification');bin_dir=pathlib.Path('/workspace/tooling/rustup/toolchains/stable-x86_64-unknown-linux-gnu/bin')
env=os.environ.copy();env['CARGO_HOME']='/workspace/tooling/cargo';env['RUSTC']=str(bin_dir/'rustc');env['RUSTDOC']=str(bin_dir/'rustdoc');env['PATH']=str(bin_dir)+os.pathsep+env.get('PATH','')
lock_before=(repo/'Cargo.lock').read_bytes()
def run(stage,cmd,timeout=1200):
 out=root/(stage+'.stdout.log');err=root/(stage+'.stderr.log');start=time.time();timed_out=False
 with out.open('xb') as a,err.open('xb') as b:
  proc=subprocess.Popen(cmd,cwd=repo,env=env,stdout=a,stderr=b,start_new_session=True)
  print(json.dumps({'started':stage,'pid':proc.pid,'command':cmd}),flush=True)
  try:code=proc.wait(timeout=timeout)
  except subprocess.TimeoutExpired:
   timed_out=True;os.killpg(proc.pid,signal.SIGTERM)
   try:code=proc.wait(timeout=5)
   except subprocess.TimeoutExpired:os.killpg(proc.pid,signal.SIGKILL);code=proc.wait(timeout=5)
 d={'stage':stage,'command':cmd,'cwd':str(repo),'pid':proc.pid,'started_utc':datetime.datetime.fromtimestamp(start,datetime.timezone.utc).isoformat(),'elapsed_seconds':time.time()-start,'exit_code':code,'timed_out':timed_out,'stopped':proc.poll() is not None,'pid_absent':not pathlib.Path('/proc/'+str(proc.pid)).exists(),'network_allowed':stage=='locked-fetch','compiler_jobs':0 if stage=='locked-fetch' else 1,'logs':[]}
 for p in (out,err):
  data=p.read_bytes();d['logs'].append({'path':str(p),'bytes':len(data),'sha256':hashlib.sha256(data).hexdigest()})
 assert (repo/'Cargo.lock').read_bytes()==lock_before,'lock changed'
 (root/(stage+'.process.json')).write_text(json.dumps(d,indent=2)+'\n');print(json.dumps(d),flush=True);print(err.read_text()[-4000:],flush=True)
 return code
code=run('locked-fetch',[str(bin_dir/'cargo'),'fetch','--locked','--target','x86_64-unknown-linux-gnu'],300)
if code:raise SystemExit(code)
common=['-p','ironleaf-world','--locked','--offline','-j1','--target-dir',str(root/'target'),'-v']
for stage,cmd in [('debug-v2',[str(bin_dir/'cargo'),'test',*common,'--test','unadjusted_normalization']),('release',[str(bin_dir/'cargo'),'test',*common,'--release','--test','unadjusted_normalization']),('doctests',[str(bin_dir/'cargo'),'test',*common,'--doc','unadjusted_normalization']),('clippy',[str(bin_dir/'cargo'),'clippy',*common,'--all-targets','--','-D','warnings']),('format-v2',[str(bin_dir/'rustfmt'),'--edition','2024','--check','--config','skip_children=true','crates/ironleaf-world/src/unadjusted_normalization.rs','crates/ironleaf-world/tests/unadjusted_normalization.rs','crates/ironleaf-world/src/lib.rs'])]:
 if run(stage,cmd):raise SystemExit(1)
