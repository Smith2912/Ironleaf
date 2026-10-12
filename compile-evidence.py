#!/usr/bin/env python3
"""Compile-only, isolated, locked M77 evidence generator. Never runs a binary."""
import hashlib,json,os,pathlib,resource,shutil,subprocess,sys,time

ROOT=pathlib.Path(__file__).resolve().parent
PIN='1427b04040af77c35c10e3c016ed60e4127bc0c7'
PREFIX=pathlib.Path('/workspace/tooling/openssl-3.5.9')
VENDOR=pathlib.Path(os.environ.get('M77_VENDOR_DIR','/workspace/ironleaf-reference-results/safe-rust-wrapper-20261011/vendor'))
CARGO=pathlib.Path('/workspace/tooling/cargo/bin/cargo')
RUSTC=pathlib.Path('/workspace/tooling/cargo/bin/rustc')
GENERATED={'REVIEW_INPUTS.json','GENERATED_INVENTORY.json','SOURCE_INPUTS.json','worker-compile-receipt.json','combined-compile-receipt.json'}

def sha(path):
 h=hashlib.sha256()
 with path.open('rb') as f:
  for block in iter(lambda:f.read(1024*1024),b''):h.update(block)
 return h.hexdigest()

def source_inputs():
 result={}
 for base in (ROOT/'fixture',ROOT/'crates',ROOT/'scratch'):
  for p in base.rglob('*'):
   if p.is_file() and '.m77-target' not in p.parts and 'runtime' not in p.parts and p.name not in GENERATED:
    rel=p.relative_to(ROOT).as_posix();result[rel]={'bytes':p.stat().st_size,'sha256':sha(p)}
 for p in (ROOT/'Cargo.toml',ROOT/'Cargo.lock'):
  result[p.relative_to(ROOT).as_posix()]={'bytes':p.stat().st_size,'sha256':sha(p)}
 return dict(sorted(result.items()))

def limits():
 for key,value in ((resource.RLIMIT_AS,4294967296),(resource.RLIMIT_FSIZE,536870912),(resource.RLIMIT_NOFILE,256),(resource.RLIMIT_NPROC,256),(resource.RLIMIT_CORE,0)):
  resource.setrlimit(key,(value,value))

def tool_version(path):
 env={'PATH':'/usr/local/bin:/usr/bin:/bin','RUSTUP_HOME':'/workspace/tooling/rustup','RUSTUP_TOOLCHAIN':'stable'}
 return subprocess.run([str(path),'--version','--verbose'],capture_output=True,text=True,timeout=10,env=env).stdout

def main():
 if len(sys.argv)!=2 or sys.argv[1] not in ('worker','combined'):raise SystemExit('usage: compile-evidence.py worker|combined')
 recipe=sys.argv[1];target=ROOT/'.m77-target'/recipe
 if target.exists():shutil.rmtree(target)
 target.mkdir(parents=True)
 if not VENDOR.is_dir():raise SystemExit('reviewed vendor directory missing: '+str(VENDOR))
 config=ROOT/'.cargo'/'config.toml';config.parent.mkdir(exist_ok=True)
 config.write_text('[source.crates-io]\nreplace-with = "reviewed-vendor"\n[source.reviewed-vendor]\ndirectory = '+json.dumps(str(VENDOR))+'\n[net]\noffline = true\n[build]\njobs = 2\n')
 inputs=source_inputs();(ROOT/'SOURCE_INPUTS.json').write_text(json.dumps({'target_commit':PIN,'files':inputs},sort_keys=True,indent=2)+'\n')
 lock=ROOT/'fixture'/'Cargo.lock' if recipe=='worker' else ROOT/'scratch/auth-admission-candidate'/'Cargo.lock';lock_before=sha(lock)
 common=['--locked','--offline','-j2','--message-format=json-render-diagnostics']
 if recipe=='worker':
  manifest=ROOT/'fixture/Cargo.toml';steps=[('worker-build',['build',*common,'--manifest-path',str(manifest)]),('worker-clippy',['clippy',*common,'--manifest-path',str(manifest),'--','-D','warnings'])]
 else:
  manifest=ROOT/'scratch/auth-admission-candidate/Cargo.toml';steps=[('combined-no-run',['test','--no-run',*common,'--manifest-path',str(manifest),'--features','native-http','--lib']),('combined-clippy',['clippy','--all-targets',*common,'--manifest-path',str(manifest),'--features','native-http','--','-D','warnings'])]
 env=os.environ.copy()
 for key in list(env):
  if key.startswith(('CARGO_TARGET_','CARGO_ENCODED_RUSTFLAGS','RUSTFLAGS','LD_PRELOAD','LD_AUDIT','LD_LIBRARY_PATH','OPENSSL_','PKG_CONFIG')):env.pop(key,None)
 env.update(PATH='/usr/local/bin:/usr/bin:/bin',RUSTUP_HOME='/workspace/tooling/rustup',RUSTUP_TOOLCHAIN='stable',CARGO_HOME='/workspace/tooling/cargo',CARGO_NET_OFFLINE='true',CARGO_INCREMENTAL='0',CARGO_TARGET_DIR=str(target),IRONLEAF_OPENSSL_359_PREFIX=str(PREFIX),OPENSSL_DIR=str(PREFIX),OPENSSL_LIB_DIR=str(PREFIX/'lib'),OPENSSL_INCLUDE_DIR=str(PREFIX/'include'),OPENSSL_STATIC='0',OPENSSL_NO_VENDOR='1',RUSTFLAGS='-C link-arg=-Wl,-rpath,/workspace/tooling/openssl-3.5.9/lib',LD_LIBRARY_PATH='',LD_PRELOAD='',LD_AUDIT='',OPENSSL_CONF='/dev/null',OPENSSL_CONF_INCLUDE='/nonexistent',OPENSSL_MODULES='/nonexistent',OPENSSL_ENGINES='/nonexistent',TMPDIR=str(ROOT/'.m77-tmp'))
 pathlib.Path(env['TMPDIR']).mkdir(exist_ok=True)
 receipt={'receipt_kind':'compile-only source/package evidence','target_commit':PIN,'runtime_executed':False,'recipe':recipe,'isolated_target':str(target),'source_inputs_file':'SOURCE_INPUTS.json','source_inputs_sha256':sha(ROOT/'SOURCE_INPUTS.json'),'source_input_count':len(inputs),'cargo_lock':str(lock.relative_to(ROOT)),'cargo_lock_sha256_before':lock_before,'environment':{k:env[k] for k in sorted(env) if k in ('RUSTUP_HOME','RUSTUP_TOOLCHAIN','CARGO_HOME','CARGO_NET_OFFLINE','CARGO_INCREMENTAL','CARGO_TARGET_DIR','IRONLEAF_OPENSSL_359_PREFIX','OPENSSL_DIR','OPENSSL_LIB_DIR','OPENSSL_INCLUDE_DIR','OPENSSL_STATIC','OPENSSL_NO_VENDOR','RUSTFLAGS','LD_LIBRARY_PATH','LD_PRELOAD','LD_AUDIT','OPENSSL_CONF','OPENSSL_CONF_INCLUDE','OPENSSL_MODULES','OPENSSL_ENGINES','TMPDIR')},'toolchain':{'cargo':tool_version(CARGO),'rustc':tool_version(RUSTC)},'steps':[]}
 for label,args in steps:
  log=ROOT/(label+'.log');start=time.monotonic();artifacts={}
  with log.open('w') as output:
   child=subprocess.Popen([str(CARGO),*args],cwd=ROOT,env=env,stdout=subprocess.PIPE,stderr=subprocess.STDOUT,text=True,start_new_session=True,preexec_fn=limits)
   try:
    for line in child.stdout:
     output.write(line)
     try:obj=json.loads(line)
     except json.JSONDecodeError:continue
     if obj.get('reason')=='compiler-artifact':
      for name in obj.get('filenames',[]):
       p=pathlib.Path(name)
       if p.is_file() and target in p.parents:artifacts[str(p.relative_to(ROOT))]={'bytes':p.stat().st_size,'sha256':sha(p)}
    code=child.wait(timeout=180)
   except subprocess.TimeoutExpired:
    os.killpg(child.pid,9);child.wait(timeout=5);code=-9
  receipt['steps'].append({'step':label,'argv':[str(CARGO),*args],'exit':code,'elapsed':time.monotonic()-start,'deadline':180,'log':log.name,'log_sha256':sha(log),'artifacts':dict(sorted(artifacts.items()))})
  if code:break
 receipt['cargo_lock_sha256_after']=sha(lock);receipt['cargo_lock_unchanged']=receipt['cargo_lock_sha256_after']==lock_before
 receipt['passed']=all(s['exit']==0 for s in receipt['steps']) and receipt['cargo_lock_unchanged']
 (ROOT/(recipe+'-compile-receipt.json')).write_text(json.dumps(receipt,sort_keys=True,indent=2)+'\n')
 return 0 if receipt['passed'] else 1

if __name__=='__main__':raise SystemExit(main())
