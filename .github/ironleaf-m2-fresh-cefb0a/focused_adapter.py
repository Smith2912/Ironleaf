"""Bounded exact test discovery followed by exact execution within owned group."""
import json, os, re, subprocess, sys
from pathlib import Path
# The launcher verifies the complete bundle before this isolated child starts.
# Isolated Python does not add the script directory to sys.path.
sys.path.insert(0, str(Path(os.path.abspath(__file__)).parent))
from log_acceptance import HEADER
BEGIN=b'IRONLEAF_FOCUSED_BEGIN_V1\n'; END=b'IRONLEAF_FOCUSED_END_V1\n'

def verify_list(data, exe, case):
    if len(data)>1024*1024 or not data.endswith(b'\n') or b'\r' in data: raise ValueError('invalid list size or framing')
    lines=data.splitlines(); headers=[HEADER.fullmatch(s) for s in lines if s.lstrip().startswith(b'Running ')]
    if len(headers)!=1 or not headers[0] or headers[0].group('exe').decode()!=exe: raise ValueError('wrong or ambiguous list executable')
    names=[s for s in lines if s.endswith(b': test') or s.endswith(b': benchmark')]
    if names != [(case+': test').encode()]: raise ValueError('missing or extra listed case')
    if sum(1 for s in lines if s==b'1 test, 0 benchmarks') != 1: raise ValueError('invalid list count')

def discover(cmd, limit=1024*1024):
    # A pipe makes the cap active even for unlinked or anonymous files.  On
    # overflow, close the reader and return without reaping: the outer owned
    # supervisor keeps its session-leader identity and stops all descendants.
    child=subprocess.Popen([*cmd, '--list'], stdin=subprocess.DEVNULL,
                           stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
                           close_fds=True, bufsize=0)
    chunks=[]; total=0
    try:
        while True:
            chunk=child.stdout.read(min(65536, limit+1-total))
            if not chunk: break
            total += len(chunk)
            if total > limit: return None
            chunks.append(chunk)
    finally:
        child.stdout.close()
    if child.wait()!=0: return None
    return b''.join(chunks)

def main():
    if len(sys.argv)!=2:return 64
    data=json.loads(Path(__file__).with_name('focused_cases.json').read_text())
    rows=data['cases']; out=sys.stdout.buffer
    if len(rows)!=39 or len({(r['exe'],r['case']) for r in rows})!=39:raise ValueError('invalid selection')
    out.write(BEGIN);out.flush()
    for i,r in enumerate(rows):
        cmd=[sys.argv[1],'test','-p',r['package'],*r['target'],'--locked','--offline','-j1',r['case'],'--','--exact']
        raw=discover(cmd)
        if raw is None:return 1
        verify_list(raw,r['exe'],r['case'])
        out.write(f'IRONLEAF_FOCUSED_LIST {i}\n'.encode());out.write(raw);out.write(f'IRONLEAF_FOCUSED_TEST {i}\n'.encode());out.flush()
        p=subprocess.Popen([*cmd,'--test-threads=1'],stdin=subprocess.DEVNULL,stdout=out,stderr=subprocess.STDOUT,close_fds=True)
        rc=p.wait()
        if rc:return rc if rc>0 else 128-rc
        out.write(f'IRONLEAF_FOCUSED_DONE {i}\n'.encode());out.flush()
    out.write(END);out.flush();return 0
if __name__=='__main__':sys.exit(main())
