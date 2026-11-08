"""Verify exact ordered list and test evidence from the closed supervised phase."""
from focused_adapter import BEGIN, END, verify_list, validate_selection
from cargo_adapter import BEGIN as CBEGIN, END as CEND
from log_acceptance import InvalidLog, accept, MAX_BYTES

def accept_focused(raw, rows):
    if not isinstance(raw,bytes) or len(raw)>MAX_BYTES or len(rows)!=59 or len({(r['exe'],r['case']) for r in rows})!=59:raise InvalidLog('invalid selection')
    try: validate_selection(rows)
    except (ValueError, KeyError, TypeError) as error: raise InvalidLog('invalid binding') from error
    if not raw.startswith(BEGIN) or not raw.endswith(END):raise InvalidLog('invalid sequence')
    body=raw[len(BEGIN):-len(END)]
    for i,r in enumerate(rows):
        first=f'IRONLEAF_FOCUSED_LIST {i}\n'.encode();mid=f'IRONLEAF_FOCUSED_TEST {i}\n'.encode();last=f'IRONLEAF_FOCUSED_DONE {i}\n'.encode()
        if not body.startswith(first):raise InvalidLog('missing list')
        parts=body[len(first):].split(mid,1)
        if len(parts)!=2:raise InvalidLog('missing test')
        listed,body=parts
        try:verify_list(listed,r['exe'],r['case'])
        except ValueError as e:raise InvalidLog(str(e)) from e
        parts=body.split(last,1)
        if len(parts)!=2:raise InvalidLog('missing done')
        tested,body=parts
        if b'IRONLEAF_FOCUSED_' in tested:raise InvalidLog('unexpected marker')
        accept(CBEGIN+tested+CEND+b'0\n',{r['exe']:[r['case']]},allow_filtered=True,exact_cases=True)
    if body:raise InvalidLog('extra output')
    return len(rows)
