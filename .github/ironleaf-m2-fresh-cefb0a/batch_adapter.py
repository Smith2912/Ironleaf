"""Draft only: run pre-reviewed test batches inside the existing owned process group."""
import json, signal, subprocess, sys
from pathlib import Path
# The launcher has verified this fixed bundle before starting this isolated
# child. Python -I omits the script directory, so admit that directory only.
if __name__ == '__main__':
    sys.path.insert(0, str(Path(__file__).absolute().parent))
BEGIN=b"IRONLEAF_BATCH_SEQUENCE_BEGIN_V1\n"
END=b"IRONLEAF_BATCH_SEQUENCE_END_V1\n"

def main():
    if len(sys.argv)!=2: return 64
    cargo=sys.argv[1]
    data=json.loads(Path(__file__).with_name('batches.json').read_text())
    # Imported after module initialization to avoid the framing-module cycle.
    from batch_gate import accept_batch
    from cargo_adapter import BEGIN as CARGO_BEGIN, END as CARGO_END
    from log_acceptance import InvalidLog, MAX_BYTES
    maximum = MAX_BYTES - len(CARGO_BEGIN) - len(CARGO_END) - 2
    out=sys.stdout.buffer
    class Interrupted(Exception):
        def __init__(self, sig): self.sig=sig
    def stop(sig, _frame): raise Interrupted(sig)
    old={s:signal.signal(s,stop) for s in (signal.SIGTERM,signal.SIGINT)}
    try:
        out.write(BEGIN); out.flush()
        for i,b in enumerate(data['batches']):
            out.write(f'IRONLEAF_BATCH_BEGIN {i}\n'.encode());out.flush()
            cmd=[cargo,'test','-p',b['package'],*b['target'],'--locked','--offline','-j1']
            if b.get('features'): cmd += ['--features', ','.join(b['features'])]
            if b['filter']: cmd.append(b['filter'])
            cmd += ['--','--test-threads=1']
            if b['exact']: cmd.append('--exact')
            child=subprocess.Popen(cmd,stdin=subprocess.DEVNULL,stdout=subprocess.PIPE,stderr=subprocess.STDOUT,close_fds=True)
            block=bytearray()
            try:
                while True:
                    chunk=child.stdout.read1(65536)
                    if not chunk: break
                    if len(block)+len(chunk)>maximum: return 65
                    block.extend(chunk);out.write(chunk);out.flush()
            finally:
                child.stdout.close()
            rc=child.wait()
            if rc: return rc if rc>0 else 128-rc
            try: accept_batch(bytes(block), b)
            except InvalidLog: return 65
            out.write(f'IRONLEAF_BATCH_END {i} exit=0\n'.encode());out.flush()
        out.write(END);out.flush();return 0
    except Interrupted as e: return 128+e.sig
    finally:
        for sig,handler in old.items():signal.signal(sig,handler)
if __name__=='__main__': sys.exit(main())
