import os,pathlib,subprocess,time,json,hashlib,signal,datetime
root=pathlib.Path('/workspace/g2-qualification-61442015');repo=pathlib.Path('/workspace/Ironleaf-g2-qualification')
bin_dir=pathlib.Path('/workspace/tooling/rustup/toolchains/stable-x86_64-unknown-linux-gnu/bin')
env=os.environ.copy();env['CARGO_HOME']='/workspace/tooling/cargo';env['RUSTC']=str(bin_dir/'rustc');env['RUSTDOC']=str(bin_dir/'rustdoc');env['PATH']=str(bin_dir)+os.pathsep+env.get('PATH','')
commands=[('debug',[str(bin_dir/'cargo'),'test','-p','ironleaf-world','--test','unadjusted_normalization','--locked','--offline','-j1','--target-dir',str(root/'target'),'-v']),('format',[str(bin_dir/'rustfmt'),'--edition','2024','--check','--config','skip_children=true','crates/ironleaf-world/src/unadjusted_normalization.rs','crates/ironleaf-world/tests/unadjusted_normalization.rs','crates/ironleaf-world/src/lib.rs'])]
for stage,cmd in commands:
 out=root/(stage+'.stdout.log');err=root/(stage+'.stderr.log');start=time.time();timed_out=False
 with out.open('xb') as a,err.open('xb') as b:
  proc=subprocess.Popen(cmd,cwd=repo,env=env,stdout=a,stderr=b,start_new_session=True)
  try:code=proc.wait(timeout=1200)
  except subprocess.TimeoutExpired:
   timed_out=True;os.killpg(proc.pid,signal.SIGTERM)
   try:code=proc.wait(timeout=5)
   except subprocess.TimeoutExpired:os.killpg(proc.pid,signal.SIGKILL);code=proc.wait(timeout=5)
 receipt={'stage':stage,'command':cmd,'cwd':str(repo),'pid':proc.pid,'started_utc':datetime.datetime.fromtimestamp(start,datetime.timezone.utc).isoformat(),'elapsed_seconds':time.time()-start,'exit_code':code,'timed_out':timed_out,'stopped':proc.poll() is not None,'pid_absent':not pathlib.Path('/proc/'+str(proc.pid)).exists(),'per_process_environment_overrides':{k:env[k] for k in ['CARGO_HOME','RUSTC','RUSTDOC','PATH']},'logs':[]}
 for p in (out,err):
  data=p.read_bytes();receipt['logs'].append({'path':str(p),'bytes':len(data),'sha256':hashlib.sha256(data).hexdigest()})
 (root/(stage+'.process.json')).write_text(json.dumps(receipt,indent=2)+'\n')
 print(json.dumps({'stage':stage,'pid':proc.pid,'exit_code':code,'stopped':receipt['stopped'],'pid_absent':receipt['pid_absent']}),flush=True)
 print(err.read_text()[:4000],flush=True)
