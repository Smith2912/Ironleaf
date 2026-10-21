"""One separately admitted metadata job. Original code; no reference/runtime launch."""
import base64
import hashlib
import json
import os
from pathlib import Path
import selectors
import subprocess
import sys
import time

ROOT=Path(__file__).resolve().parent
PROBE_SHA='e2730f5dea6f1a9ed77a95e0d2160a79fd3b572943d2c6f51113dfd81742e940'
MAX_PROBE=1048576
MAX_MODEL=131072
MAX_STDERR=16384
MAX_OWN_STDOUT=2097152
CHUNK=4096
FLAGS=('runtime_admitted','provenance_attested','reference_attempt_started')
START=time.monotonic()
DEADLINE=START+210
WRITTEN=0

class JobFailure(Exception): pass

def emit(value,terminal=False):
    global WRITTEN
    if not terminal and time.monotonic()>=DEADLINE:raise JobFailure('aggregate_deadline_before_output')
    raw=('IRONLEAF_METADATA_V2 '+json.dumps(value,sort_keys=True,separators=(',',':'),ensure_ascii=True)+'\n').encode('ascii')
    ceiling=MAX_OWN_STDOUT if terminal else MAX_OWN_STDOUT-4096
    if WRITTEN+len(raw)>ceiling:raise JobFailure('owned_stdout_budget')
    sys.stdout.buffer.write(raw);sys.stdout.buffer.flush();WRITTEN+=len(raw)

def frames(label,raw,returncode):
    digest=hashlib.sha256(raw).hexdigest();count=(len(raw)+CHUNK-1)//CHUNK
    emit(dict(kind='begin',label=label,bytes=len(raw),sha256=digest,chunks=count,chunk_bytes=CHUNK))
    for i in range(count):
        emit(dict(kind='chunk',label=label,index=i,data=base64.b64encode(raw[i*CHUNK:(i+1)*CHUNK]).decode('ascii')))
    emit(dict(kind='end',label=label,bytes=len(raw),sha256=digest,chunks=count,returncode=returncode))
    return digest

def stop(proc):
    # Reviewed children contain no fork/subprocess path. Stop only this owned child.
    if proc.poll() is None:
        proc.terminate()
        try:proc.wait(timeout=2)
        except subprocess.TimeoutExpired:proc.kill();proc.wait(timeout=2)

def child(name,args,seconds,maximum,environment):
    deadline=min(DEADLINE,time.monotonic()+seconds)
    if time.monotonic()>=deadline:raise JobFailure('aggregate_deadline_before_child')
    command=['/usr/bin/python3','-I','-B',str(ROOT/name),*args]
    output=bytearray();error=bytearray()
    with subprocess.Popen(command,stdin=subprocess.DEVNULL,stdout=subprocess.PIPE,
      stderr=subprocess.PIPE,env=environment,cwd=ROOT,start_new_session=True) as proc:
        selector=selectors.DefaultSelector()
        try:
            selector.register(proc.stdout,selectors.EVENT_READ,'stdout')
            selector.register(proc.stderr,selectors.EVENT_READ,'stderr')
            while selector.get_map():
                remaining=deadline-time.monotonic()
                if remaining<=0:raise JobFailure('child_deadline_'+name)
                for key,_ in selector.select(min(0.1,remaining)):
                    block=os.read(key.fileobj.fileno(),4096)
                    if not block:selector.unregister(key.fileobj);continue
                    target=output if key.data=='stdout' else error
                    cap=maximum if key.data=='stdout' else MAX_STDERR
                    if len(target)+len(block)>cap:raise JobFailure('child_'+key.data+'_budget_'+name)
                    target.extend(block)
            remaining=deadline-time.monotonic()
            if remaining<=0:raise JobFailure('child_deadline_'+name)
            try:rc=proc.wait(timeout=remaining)
            except subprocess.TimeoutExpired:raise JobFailure('child_deadline_'+name) from None
        finally:
            selector.close();stop(proc)
    if error:
        emit(dict(kind='child_stderr_refused',child=name,bytes=len(error),sha256=hashlib.sha256(error).hexdigest(),returncode=rc))
        raise JobFailure('nonempty_stderr_'+name)
    return bytes(output),rc

def parse(raw):
    if not raw.endswith(b'\n') or raw.count(b'\n')!=1:raise JobFailure('one_JSON_line_required')
    try:value=json.loads(raw)
    except (ValueError,UnicodeError):raise JobFailure('JSON_parse_failed') from None
    if not isinstance(value,dict):raise JobFailure('JSON_object_required')
    return value

def verify_inputs():
    raw=(ROOT/'run-manifest.json').read_bytes()
    if len(raw)>16384:raise JobFailure('manifest_size')
    manifest=json.loads(raw)
    expected={'probe_executor_metadata.py','guard_models.py','output_reserve_model.py','run_metadata_job.py'}
    if {x['name'] for x in manifest['helpers']}!=expected:raise JobFailure('manifest_allowlist')
    if manifest['probe_sha256']!=PROBE_SHA:raise JobFailure('manifest_probe_binding')
    for item in manifest['helpers']:
        data=(ROOT/item['name']).read_bytes()
        if len(data)!=item['bytes'] or hashlib.sha256(data).hexdigest()!=item['sha256']:
            raise JobFailure('helper_pin_'+item['name'])
    emit(dict(kind='inputs_verified',manifest_sha256=hashlib.sha256(raw).hexdigest(),probe_sha256=PROBE_SHA,helpers=4))

def model(label,name,args,expected_tests,seconds,environment):
    raw,rc=child(name,args,seconds,MAX_MODEL,environment)
    digest=frames(label,raw,rc)
    result=parse(raw)
    if rc!=0 or result.get('source_sha256')!=PROBE_SHA:raise JobFailure('model_return_or_source_'+label)
    if (result.get('tests_run')!=expected_tests or result.get('failures')!=0 or result.get('errors')!=0
      or result.get('skips')!=0 or result.get('success') is not True):raise JobFailure('model_counts_'+label)
    for key in ['actual_probe_main_run','host_software_read','kernel_alarm_certified']:
        if result.get(key) is not False:raise JobFailure('model_scope_'+label)
    if label=='guards' and result.get('POSIX_IO')!='OWNED_TINY_FIXTURES_ONLY':raise JobFailure('POSIX_models_missing')
    if label=='envelope' and (result.get('POSIX_IO')!='NOTRUN' or result.get('actual_main_exit2_branch_AST_verified') is not True):
        raise JobFailure('envelope_model_scope')
    emit(dict(kind='models_pass',label=label,tests=expected_tests,sha256=digest,host_probe_started=False))

def main():
    if sys.platform!='linux' or len(sys.argv)!=1:raise JobFailure('Linux_no_arguments_required')
    verify_inputs()
    model_environment={'LANG':'C','LC_ALL':'C'}
    model_deadline=min(DEADLINE,time.monotonic()+120)
    model('guards','guard_models.py',['--all','--probe-source',str(ROOT/'probe_executor_metadata.py')],23,
      model_deadline-time.monotonic(),model_environment)
    model('envelope','output_reserve_model.py',['--probe-source',str(ROOT/'probe_executor_metadata.py')],7,
      model_deadline-time.monotonic(),model_environment)
    environment=dict(model_environment)
    for key in ['JAVA_HOME_25_X64','ImageOS','ImageVersion']:
        value=os.environ.get(key)
        if value is not None:environment[key]=value
    emit(dict(kind='models_complete_before_probe',tests=30,probe_sha256=PROBE_SHA))
    raw,rc=child('probe_executor_metadata.py',[],70,MAX_PROBE,environment)
    digest=frames('metadata',raw,rc)
    result=parse(raw)
    if result.get('schema')!='ironleaf-installed-executor-metadata-v1':raise JobFailure('probe_schema')
    for key in FLAGS:
        if result.get(key) is not False:raise JobFailure('qualification_flag_'+key)
    if rc!=0:raise JobFailure('probe_nonzero_'+str(rc))
    if result.get('status')!='collected_not_runtime_qualified' or result.get('required_metadata_present') is not True:
        raise JobFailure('incomplete_metadata')
    emit(dict(kind='terminal',status='metadata_collected_not_runtime_qualified',probe_returncode=rc,
      probe_stdout_bytes=len(raw),probe_stdout_sha256=digest,models_pass=30,runtime_admitted=False,
      provenance_attested=False,reference_attempt_started=False,elapsed_seconds=time.monotonic()-START),terminal=True)
    return 0

if __name__=='__main__':
    try:code=main()
    except (JobFailure,OSError,ValueError,KeyError,TypeError) as error:
        reason=str(error)[:256] if isinstance(error,JobFailure) else type(error).__name__
        emit(dict(kind='terminal',status='failed_unqualified',reason=reason,runtime_admitted=False,
          provenance_attested=False,reference_attempt_started=False,elapsed_seconds=time.monotonic()-START),terminal=True)
        code=2
    raise SystemExit(code)
