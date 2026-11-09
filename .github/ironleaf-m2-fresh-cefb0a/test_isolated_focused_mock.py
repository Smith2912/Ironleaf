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
  self.assertEqual(result.stdout.count(b"IRONLEAF_FOCUSED_LIST "), 78)
  self.assertEqual(result.stdout.count(b"IRONLEAF_FOCUSED_DONE "), 78)

if __name__ == "__main__": unittest.main()
