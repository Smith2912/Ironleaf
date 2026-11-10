import os, subprocess, sys, tempfile, unittest
from pathlib import Path

class IsolatedFocusedTests(unittest.TestCase):
 def test_real_isolated_interpreter_runs_adapter_with_mock_cargo(self):
  adapter = Path(__file__).with_name("focused_adapter.py")
  program = r'''
import io, os, runpy, subprocess, sys
from pathlib import Path
adapter = sys.argv[1]
sys.argv = [adapter, "fake-cargo"]
class Child:
 def __init__(self, cmd, **kw):
  package=cmd[cmd.index("-p")+1]
  case=cmd[cmd.index("--")-1]
  manifest = "scratch/auth-admission-candidate/Cargo.toml" if package == "ironleaf-auth-admission-candidate" else "Cargo.toml"
  assert cmd[cmd.index("--manifest-path")+1] == str(Path(os.environ["SOURCE_DIR"])/manifest)
  renderer = ("::shared_items_model_tests::" in case or "::earned_item_credit_tests::" in case or "shared_initial_plan::tests::" in case or "::guarded_initial_plan_tests::" in case or "::tests::actual_model::" in case or case.endswith("::actual_model_loading_receipt_ack_batch_loaded_gate_play") or case.endswith("::actual_model_retirement_checkpoint_reopens_complete_v2_state") or case.endswith("::actual_recovery_guard_has_three_exact_heads_and_twenty_five_frames"))
  feature = "shared-play" if package == "ironleaf-host" else "shared-snapshot-renderer" if renderer else None
  assert ("--features" in cmd) == (feature is not None)
  if feature: assert cmd[cmd.index("--features")+1] == feature
  assert "--locked" in cmd and "--offline" in cmd and "-j1" in cmd
  assert "--exact" in cmd
  package=cmd[cmd.index("-p")+1]
  if "--lib" in cmd:
   exe=package.replace("-", "_"); target="unittests src/lib.rs"
  else:
   exe=cmd[cmd.index("--test")+1]; target="tests/"+exe+".rs"
  case=cmd[cmd.index("--")-1]
  header=f"     Running {target} (/tmp/target/debug/deps/{exe}-abc123)\n"
  if "--list" in cmd:
   payload=header+case+": test\n\n1 test, 0 benchmarks\n"
  else:
   payload=header+"\nrunning 1 test\ntest "+case+" ... ok\n\ntest result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 1 filtered out; finished in 0.00s\n"
  if "--list" in cmd: self.stdout=io.BytesIO(payload.encode())
  else: kw["stdout"].write(payload.encode());kw["stdout"].flush()
 def wait(self): return 0
subprocess.Popen=Child
runpy.run_path(adapter, run_name="__main__")
'''
  with tempfile.TemporaryDirectory() as directory:
   env = dict(os.environ, TMPDIR=directory, SOURCE_DIR=directory)
   result = subprocess.run([sys.executable, "-I", "-S", "-B", "-c", program, str(adapter)], env=env, stdout=subprocess.PIPE, stderr=subprocess.PIPE, timeout=30)
  self.assertEqual(result.returncode, 0, result.stderr.decode("utf-8", "replace"))
  self.assertTrue(result.stdout.startswith(b"IRONLEAF_FOCUSED_BEGIN_V1\n"))
  self.assertTrue(result.stdout.endswith(b"IRONLEAF_FOCUSED_END_V1\n"))
  self.assertEqual(result.stdout.count(b"IRONLEAF_FOCUSED_LIST "), 13)
  self.assertEqual(result.stdout.count(b"IRONLEAF_FOCUSED_DONE "), 13)

 def test_native_storage_isolated_profile_and_missing_discovery(self):
  from focused_adapter import NATIVE_STORAGE_PROFILE
  from focused_gate import accept_focused
  import json
  adapter=Path(__file__).with_name('focused_adapter.py')
  rows=json.loads(Path(__file__).with_name('focused_storage_cases.json').read_text())['cases']
  program=r'''
import io, os, runpy, subprocess, sys
from pathlib import Path
adapter, mode = sys.argv[1:]
sys.argv=[adapter,'fake-cargo','native-storage-v1']
class Child:
 def __init__(self,cmd,**kw):
  assert cmd[0]=='fake-cargo' and cmd[1]=='test'
  assert cmd[cmd.index('--manifest-path')+1]==str(Path(os.environ['SOURCE_DIR'])/'Cargo.toml')
  selected=cmd[cmd.index('--')-1]
  integration=selected=='shared_alpha_owner::shared_model_api::declaration_projection_tests::declaration_requires_all_items_and_exact_present_menu'
  supervisor=selected=='profile_tests::shared_profile_requires_resume_and_builds_exact_worker_selection'
  controller=selected=='lifecycle_profile_tests::selection_and_deadlines_are_bounded_without_extra_terminal_reserve'
  guarded=selected.startswith('guarded_startup::tests::')
  if integration:
   assert cmd[cmd.index('-p')+1]=='ironleaf-integration' and '--features' not in cmd and '--lib' in cmd
  else:
   assert cmd[cmd.index('-p')+1]=='ironleaf-playtest-host'
   if supervisor:
    assert cmd[cmd.index('--bin')+1]=='ironleaf-playtest-supervisor' and '--features' not in cmd and '--lib' not in cmd
   elif controller:
    assert cmd[cmd.index('--bin')+1]=='ironleaf-playtest-controller' and cmd[cmd.index('--features')+1]=='outer-controller' and '--lib' not in cmd
   else:
    assert cmd[cmd.index('--features')+1]==('guarded-launch' if guarded else 'native-http') and '--lib' in cmd and '--bin' not in cmd
  assert all(f in cmd for f in ('--locked','--offline','-j1','--exact'))
  assert '--ignored' not in cmd and '--include-ignored' not in cmd
  name=cmd[cmd.index('--')-1]
  exe=('ironleaf_integration' if integration else 'ironleaf_playtest_supervisor' if supervisor else 'ironleaf_playtest_controller' if controller else 'ironleaf_playtest_host')
  target='src/bin/'+cmd[cmd.index('--bin')+1]+'.rs' if '--bin' in cmd else 'src/lib.rs'
  header='     Running unittests '+target+' (/tmp/target/debug/deps/'+exe+'-abc123)\n'
  if '--list' in cmd:
   payload=header+('\n0 tests, 0 benchmarks\n' if mode=='missing' else name+': test\n\n1 test, 0 benchmarks\n')
   self.stdout=io.BytesIO(payload.encode())
  else:
   assert '--test-threads=1' in cmd
   payload=header+'\nrunning 1 test\ntest '+name+' ... ok\n\ntest result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 1 filtered out; finished in 0.00s\n'
   kw['stdout'].write(payload.encode());kw['stdout'].flush()
 def wait(self):return 0
subprocess.Popen=Child
runpy.run_path(adapter,run_name='__main__')
'''
  for mode in ('ok','missing'):
   with self.subTest(mode=mode),tempfile.TemporaryDirectory() as directory:
    result=subprocess.run([sys.executable,'-I','-S','-B','-c',program,str(adapter),mode],env=dict(os.environ,SOURCE_DIR=directory),stdout=subprocess.PIPE,stderr=subprocess.PIPE,timeout=30)
   if mode=='ok':
    self.assertEqual(result.returncode,0,result.stderr.decode('utf-8','replace'))
    self.assertEqual(accept_focused(result.stdout,rows,NATIVE_STORAGE_PROFILE),47)
    self.assertEqual(result.stdout.count(b'IRONLEAF_FOCUSED_LIST '),47)
    self.assertEqual(result.stdout.count(b'IRONLEAF_FOCUSED_DONE '),47)
   else:
    self.assertNotEqual(result.returncode,0)
    self.assertNotIn(b'IRONLEAF_FOCUSED_END_V1',result.stdout)
    self.assertIn(b'class=selector',result.stderr)

 def test_host_storage_isolated_profile_and_missing_discovery(self):
  from focused_adapter import HOST_STORAGE_PROFILE
  from focused_gate import accept_focused
  import json
  adapter=Path(__file__).with_name('focused_adapter.py')
  rows=json.loads(Path(__file__).with_name('focused_host_storage_cases.json').read_text())['cases']
  program=r'''
import io, os, runpy, subprocess, sys
from pathlib import Path
adapter, mode = sys.argv[1:]
sys.argv=[adapter,'fake-cargo','host-storage-v1']
class Child:
 def __init__(self,cmd,**kw):
  assert cmd[0]=='fake-cargo' and cmd[1]=='test'
  assert cmd[cmd.index('--manifest-path')+1]==str(Path(os.environ['SOURCE_DIR'])/'Cargo.toml')
  assert cmd[cmd.index('-p')+1]=='ironleaf-host'
  assert cmd[cmd.index('--features')+1]=='shared-play' and '--lib' in cmd
  assert all(f in cmd for f in ('--locked','--offline','-j1','--exact'))
  assert '--ignored' not in cmd and '--include-ignored' not in cmd
  name=cmd[cmd.index('--')-1]
  header='     Running unittests src/lib.rs (/tmp/target/debug/deps/ironleaf_host-abc123)\n'
  if '--list' in cmd:
   payload=header+('\n0 tests, 0 benchmarks\n' if mode=='missing' else name+': test\n\n1 test, 0 benchmarks\n')
   self.stdout=io.BytesIO(payload.encode())
  else:
   assert '--test-threads=1' in cmd
   payload=header+'\nrunning 1 test\ntest '+name+' ... ok\n\ntest result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 1 filtered out; finished in 0.00s\n'
   kw['stdout'].write(payload.encode());kw['stdout'].flush()
 def wait(self):return 0
subprocess.Popen=Child
runpy.run_path(adapter,run_name='__main__')
'''
  for mode in ('ok','missing'):
   with self.subTest(mode=mode),tempfile.TemporaryDirectory() as directory:
    result=subprocess.run([sys.executable,'-I','-S','-B','-c',program,str(adapter),mode],env=dict(os.environ,SOURCE_DIR=directory),stdout=subprocess.PIPE,stderr=subprocess.PIPE,timeout=30)
   if mode=='ok':
    self.assertEqual(result.returncode,0,result.stderr.decode('utf-8','replace'))
    self.assertEqual(accept_focused(result.stdout,rows,HOST_STORAGE_PROFILE),4)
    self.assertEqual(result.stdout.count(b'IRONLEAF_FOCUSED_LIST '),4)
    self.assertEqual(result.stdout.count(b'IRONLEAF_FOCUSED_DONE '),4)
   else:
    self.assertNotEqual(result.returncode,0)
    self.assertNotIn(b'IRONLEAF_FOCUSED_END_V1',result.stdout)
    self.assertIn(b'class=selector',result.stderr)

if __name__ == "__main__": unittest.main()
