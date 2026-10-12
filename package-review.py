#!/usr/bin/env python3
"""Generate static package inventory and a fail-closed execution-input manifest."""
import ast,hashlib,json,pathlib

ROOT=pathlib.Path(__file__).resolve().parent
FIXTURE=ROOT/'fixture'
PIN='1427b04040af77c35c10e3c016ed60e4127bc0c7'
IMAGE='python@sha256:70729b46c69b4f1e97c4822c1af3df53a1476cf5ddc6c087c0c10bc3a5678c2f'
REQUIRED=(
 'fixture/run.py','fixture/supervisor.py','fixture/server.py','fixture/worker.py','fixture/peer.py',
 'fixture/reference.py','fixture/cfb8.py','fixture/cfb8.so','fixture/qualified-worker',
 'fixture/qualified-ignored-receiver','fixture/CFB8_COMPILE_RECEIPT.json',
 'fixture/CURRENT_PIN_CONSTRUCTOR_AUDIT.json','fixture/INDEPENDENT_BUILD_REVIEW.md',
 '/workspace/tooling/openssl-3.5.9/bin/openssl',
 '/workspace/tooling/openssl-3.5.9/lib/libcrypto.so.3',
)
APPROVED_BUILD_INPUTS={
 'fixture/qualified-worker':(67118840,'56f5825caaca9d61631feed40f3e39153804c52bbf02c70eb305537a3219cb97'),
 'fixture/qualified-ignored-receiver':(71819200,'b81ce7ff97258ac1d63107033d06404bcc77e1f4e5de4bdc7e8afc463da41e0f'),
 'fixture/cfb8.so':(15456,'1be165f991ea891e4a5ff25926b62e22ba58538f736d29c2a6e385276e7312ef'),
}

def sha(path):return hashlib.sha256(path.read_bytes()).hexdigest()
def locate(name):
 p=pathlib.Path(name);return p if p.is_absolute() else ROOT/p

tree=ast.parse((FIXTURE/'supervisor.py').read_text())
cases=None
for node in tree.body:
 if isinstance(node,ast.Assign) and any(isinstance(t,ast.Name) and t.id=='CASES' for t in node.targets):cases=ast.literal_eval(node.value)
assert isinstance(cases,tuple) and len(cases)==len(set(cases))
files={};missing=[]
for name in REQUIRED:
 p=locate(name)
 if p.is_file():files[name]={'bytes':p.stat().st_size,'sha256':sha(p)}
 else:missing.append(name)
for name,(size,digest) in APPROVED_BUILD_INPUTS.items():
 record=files.get(name)
 if record!={'bytes':size,'sha256':digest}:missing.append(name+'#approved-build-identity')
contracts=json.loads((FIXTURE/'CASE_CONTRACTS.json').read_text())
assert [c['case'] for c in contracts['cases']]==list(cases)
expected={'cases':22,'native_RSA_keys':19,'fixture_EC_keys':27}
assert len(cases)==expected['cases']
complete=not missing and contracts['target_commit']==PIN
manifest={'schema':2,'receipt_kind':'reviewed build-provenance input manifest','target_commit':PIN,'container_image':IMAGE,'complete':complete,'completeness_scope':'exact build-provenance inputs only','build_provenance_complete':complete,'runtime_executed':False,'runtime_qualified':False,'expected':expected,'files':dict(sorted(files.items())),'missing':missing}
(FIXTURE/'REVIEW_INPUTS.json').write_text(json.dumps(manifest,sort_keys=True,indent=2)+'\n')
all_files={}
for p in ROOT.rglob('*'):
 if p.is_file() and p.name not in ('REVIEW_INPUTS.json','GENERATED_INVENTORY.json') and not any(part in ('.m77-target','.m77-tmp','runtime') for part in p.parts):
  rel=p.relative_to(ROOT).as_posix();all_files[rel]={'bytes':p.stat().st_size,'sha256':sha(p)}
inventory={'receipt_kind':'generated source/package inventory','target_commit':PIN,'runtime_executed':False,'runtime_qualified':False,'build_provenance_complete':complete,'case_count':len(cases),'cases':list(cases),'expected':expected,'required_execution_inputs':{'present':len(files),'missing':missing},'files':dict(sorted(all_files.items()))}
(ROOT/'GENERATED_INVENTORY.json').write_text(json.dumps(inventory,sort_keys=True,indent=2)+'\n')
print(json.dumps({'complete':complete,'case_count':len(cases),'missing':missing,'review_inputs_sha256':sha(FIXTURE/'REVIEW_INPUTS.json'),'inventory_sha256':sha(ROOT/'GENERATED_INVENTORY.json')},sort_keys=True))
