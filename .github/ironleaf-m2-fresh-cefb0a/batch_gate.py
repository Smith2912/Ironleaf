"""Draft raw batch gate; caller must verify phase closure, bytes and pinned inputs."""
import re
from cargo_adapter import BEGIN,END
from log_acceptance import InvalidLog,accept,MAX_BYTES
from batch_adapter import BEGIN as SEQ_BEGIN,END as SEQ_END

def accept_batch(block, batch):
    if not isinstance(block, bytes) or b'IRONLEAF_BATCH_' in block or b'IRONLEAF_BATCH_SEQUENCE_' in block:
        raise InvalidLog('invalid batch payload')
    return accept(BEGIN+block+END+b'0\n', {batch['exe']: batch['cases']},
                  allow_filtered=bool(batch['filter']), exact_cases=True)

def accept_batches(raw,batches):
    if not isinstance(raw,bytes) or len(raw)>MAX_BYTES or not isinstance(batches,list) or len(batches)!=44:
        raise InvalidLog('invalid sequence or cap')
    if not raw.startswith(SEQ_BEGIN) or not raw.endswith(SEQ_END): raise InvalidLog('sequence framing')
    body=raw[len(SEQ_BEGIN):-len(SEQ_END)]; found=[]
    for i,b in enumerate(batches):
        start=f'IRONLEAF_BATCH_BEGIN {i}\n'.encode(); end=f'IRONLEAF_BATCH_END {i} exit=0\n'.encode()
        if not body.startswith(start): raise InvalidLog('missing or reordered batch')
        body=body[len(start):]
        parts=body.split(end,1)
        if len(parts)!=2: raise InvalidLog('missing batch end')
        block,body=parts
        accept_batch(block,b)
        found.extend((b['exe'],case) for case in b['cases'])
    if body or len(found)!=79 or len(set(found))!=79: raise InvalidLog('extra output or duplicate mapping')
    return len(found)
