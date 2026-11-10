"""BHC fixed profiles, scratch regressions and Java orchestration models only."""
import ast
import copy
import contextlib
import hashlib
import io
import json
import os
from pathlib import Path
import unittest
from focused_adapter import validate_selection, HOST_STORAGE_PROFILE, NATIVE_STORAGE_PROFILE
from log_acceptance import InvalidLog, accept_scratch_suite
HERE=Path(__file__).parent
class BHCControls(unittest.TestCase):
 def test_host_profile_exact_names_features_manifest_and_order(self):
  rows=json.loads((HERE/'focused_host_storage_cases.json').read_bytes())['cases']
  self.assertEqual(len(rows),4); validate_selection(rows,HOST_STORAGE_PROFILE)
  variants=[rows[:-1],rows+rows[:1],list(reversed(rows))]
  for key,value in (('package','ironleaf-playtest-host'),('target',['--lib','--features','native-http']),('manifest','scratch/auth-admission-candidate/Cargo.toml'),('case','wrong')):
   bad=copy.deepcopy(rows);bad[0][key]=value;variants.append(bad)
  for bad in variants:
   with self.assertRaises((ValueError,RuntimeError)):validate_selection(bad,HOST_STORAGE_PROFILE)
  with self.assertRaises((ValueError,RuntimeError)):validate_selection(rows,NATIVE_STORAGE_PROFILE)
 def test_scratch_suites_require_exact_regressions_without_ignored(self):
  def raw(names,ignored=0):
   return ('running '+str(len(names))+' tests\n'+''.join('test '+n+' ... ok\n' for n in names)+'test result: ok. '+str(len(names))+' passed; 0 failed; '+str(ignored)+' ignored; 0 measured; 0 filtered out; finished in 0.01s\n').encode()
  self.assertEqual(accept_scratch_suite(raw(['a','b']),('a','b'))['passed'],2)
  for data,needed in ((raw(['a']),('a','b')),(raw(['a','a']),('a',)),(raw(['a'],1),('a',)),(raw([]),('a',))):
   with self.assertRaises(InvalidLog):accept_scratch_suite(data,needed)
 def test_java_uses_existing_supervisor_and_shared_caps(self):
     # Keep the retained model identity; remainder must not execute inherited Java.
     tree=ast.parse((HERE/'qualify_nativefrontend26a5520.py').read_text())
     run=next(n for n in tree.body if isinstance(n,ast.FunctionDef) and n.name=='run')
     self.assertIn('java_syntax.observe_process(group, java_plan)',ast.unparse(run))
     main=next(n for n in tree.body if isinstance(n,ast.FunctionDef) and n.name=='main')
     text=ast.unparse(main)
     self.assertNotIn('java_syntax.prepare',text);self.assertNotIn('java_syntax.cleanup',text)
     self.assertNotIn('jdk25-version',text);self.assertNotIn('jdk25-helper-compile',text)
     self.assertLess(text.index('verify_reuse_contract'),text.index('check_mock_evidence'))
     self.assertLess(text.index('check_mock_evidence'),text.index("bounded('bootstrap'"))
 def test_java_primary_failure_survives_cleanup_refusal(self):
     # Historical name retained; no-Java settlement must preserve both failures.
     tree=ast.parse((HERE/'qualify_nativefrontend26a5520.py').read_text())
     nodes=[n for n in tree.body if isinstance(n,ast.FunctionDef) and n.name=='emit_result']
     primary={'type':'RuntimeError','message':'primary'}
     secondary={'type':'ValueError','message':'cleanup refusal'}
     def forbidden(_): raise AssertionError('Java transport must not run')
     scope=dict(canonical=lambda r:json.dumps(r,sort_keys=True),hashlib=hashlib,MIB=1048576,
                encode_settlement=lambda *args:[],emit_java_evidence=forbidden)
     exec(compile(ast.Module(body=nodes,type_ignores=[]),'actual-remainder-settlement','exec'),scope)
     result={'status':'FAIL','failure':primary,'secondary_failures':[secondary]}
     scope['emit_result'](result)
     self.assertIs(result['failure'],primary);self.assertEqual(result['secondary_failures'],[secondary])
     self.assertNotIn('java_evidence_sha256',result);self.assertFalse(scope['qualification_passed'])
class RetainedJavaEvidence(unittest.TestCase):
 def functions(self, *names, **extra):
  tree=ast.parse((HERE/'qualify_nativefrontend26a5520.py').read_text())
  selected=[n for n in tree.body if isinstance(n,ast.FunctionDef) and n.name in names]
  self.assertEqual({n.name for n in selected},set(names))
  from receipt_logic import canonical
  scope=dict(canonical=canonical,hashlib=hashlib,MIB=1048576,phase='model-only',**extra)
  exec(compile(ast.Module(body=selected,type_ignores=[]),'actual-evidence-functions','exec'),scope)
  return scope
 def test_reported_java_facts_survive_retained_transport(self):
  from log_acceptance import native_records
  plan={'source_identity':{'sha256':'c'*64},'jdk':{'modules':{'sha256':'d'*64}},
        'release_version':'25.0.1','env':{'GITHUB_TOKEN':'MUST_NOT_BE_RETAINED'}}
  phase={'label':'jdk25-helper-compile','pid':123,'leader_birth':'456',
         'argv':['/model/javac','-proc:none'],'cwd':'/model/owned',
         'java_observed_exe':{'pid':123,'exe':'/model/javac'},
         'exit':0,'stop_confirmed':True,'reader_eof':{'stdout':True,'stderr':True},
         'readers_closed':True,'outputs_closed':True,'logs':{}}
  result={'source':'a'*40,'tree':'b'*40,'status':'FAIL','events':[phase],
          'java_syntax':{'source':plan['source_identity'],'jdk':plan['jdk'],
                         'classes':[{'name':'FiniteStaticObserver.class','sha256':'e'*64}]},
          'java_cleanup':{'leftovers':False},'failure':{'phase':'later-lint'}}
  scope=self.functions('require','emit_java_evidence',java_plan=plan)
  output=io.StringIO()
  with contextlib.redirect_stdout(output): digest=scope['emit_java_evidence'](result)
  streams,records=native_records(output.getvalue().encode('ascii'))
  data=streams[('java-syntax','json')];proof=json.loads(data)
  self.assertEqual(digest,hashlib.sha256(data).hexdigest());self.assertFalse(records)
  self.assertEqual(proof['phase_proofs'],[phase]);self.assertEqual(proof['compile'],result['java_syntax'])
  self.assertEqual(proof['preflight']['jdk'],plan['jdk']);self.assertEqual(proof['cleanup'],result['java_cleanup'])
  self.assertNotIn(b'MUST_NOT_BE_RETAINED',data)
  self.assertEqual(proof['qualification_status'],'FAIL')
  self.assertIn('no helper or Minecraft execution',proof['scope'])
 def test_java_failure_keeps_available_identity_and_both_failures(self):
  from log_acceptance import native_records
  primary={'type':'RuntimeError','message':'primary'};secondary={'type':'ValueError','message':'cleanup'}
  result={'source':'a'*40,'tree':'b'*40,'status':'FAIL','failure':primary,
          'secondary_failures':[secondary],'events':[{'label':'jdk25-version','pid':123,'outputs_closed':False}]}
  scope=self.functions('require','emit_java_evidence',java_plan=None);output=io.StringIO()
  with contextlib.redirect_stdout(output):scope['emit_java_evidence'](result)
  proof=json.loads(native_records(output.getvalue().encode('ascii'))[0][('java-syntax','json')])
  self.assertEqual(proof['primary_failure'],primary);self.assertEqual(proof['secondary_failures'],[secondary])
  self.assertFalse(proof['phase_proofs'][0]['outputs_closed']);self.assertIsNone(proof['compile'])
  self.assertIsNone(proof['preflight'])
 def test_java_metadata_reserve_refuses_before_any_transport(self):
  scope=self.functions('require','emit_java_evidence');output=io.StringIO()
  with contextlib.redirect_stdout(output),self.assertRaisesRegex(RuntimeError,'metadata reserve'):
   scope['emit_java_evidence']({'java_syntax':{'untrusted_model':'x'*32769}})
  self.assertEqual(output.getvalue(),'')
 def test_java_transport_refusal_preserves_original_primary(self):
     primary={'type':'RuntimeError','message':'original phase failure'}
     def forbidden(_):raise AssertionError('obsolete Java proof must not be emitted')
     scope=self.functions('error_details','emit_result',emit_java_evidence=forbidden,
                          encode_settlement=lambda *args:[],result_emitted=False,qualification_passed=False)
     result={'status':'FAIL','failure':primary};output=io.StringIO()
     with contextlib.redirect_stdout(output):scope['emit_result'](result)
     self.assertIs(result['failure'],primary);self.assertNotIn('secondary_failures',result)
     self.assertNotIn('java_evidence_sha256',result);self.assertEqual(output.getvalue(),'')
     self.assertFalse(scope['qualification_passed'])
 def test_control_checkout_bytes_are_canonical_lf(self):
  for path in HERE.iterdir():
   if path.is_file():self.assertNotIn(b'\r',path.read_bytes(),path.name)
  attrs=(HERE.parent/'.gitattributes').read_bytes()
  self.assertIn(b'ironleaf-m2-fresh-cefb0a/** text eol=lf\n',attrs)
  workflow=HERE.parent/'workflows/ironleaf-m2-fresh-cefb0a-20261105.yml'
  self.assertNotIn(b'\r',workflow.read_bytes())
 def test_exact_storage_selectors_follow_actual_source_module_path(self):
  source=Path(os.environ['SOURCE_DIR'])/'crates/ironleaf-playtest-host/src'
  self.assertIn('pub mod session_pipeline;', (source/'lib.rs').read_text())
  self.assertIn('mod shared_config_terminal;', (source/'session_pipeline.rs').read_text())
  terminal=(source/'shared_config_terminal.rs').read_text();self.assertIn('mod storage_tests',terminal)
  rows=json.loads((HERE/'focused_storage_cases.json').read_bytes())['cases']
  for suffix in ('shared_reservations_are_empty_and_within_combined_budget','shared_phase_publication_and_restore_reuse_capacity'):
   self.assertIn('fn '+suffix,terminal)
   matches=[r['case'] for r in rows if r['case'].endswith('::'+suffix)]
   self.assertEqual(matches,['session_pipeline::shared_config_terminal::storage_tests::'+suffix])
  loop=(source/'session_loop.rs').read_text()
  self.assertIn('mod tests {',loop)
  self.assertIn('fn development_stop_in_configuration_closes_without_io_and_preserves_prior_refusal(',loop)
  self.assertEqual(rows[34]['case'],'session_loop::tests::development_stop_in_configuration_closes_without_io_and_preserves_prior_refusal')
  self.assertNotIn('session_loop::admission_preparation_tests::development_stop_in_configuration_closes_without_io_and_preserves_prior_refusal',[r['case'] for r in rows])

if __name__=='__main__':unittest.main()
