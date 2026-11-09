import runpy,unittest
from pathlib import Path
class BuildEnvironment(unittest.TestCase):
 def test_overrides_removed_proxy_retained(self):
  f=runpy.run_path(str(Path(__file__).with_name('qualify_nativefrontend26a5520.py')))['sanitize_build_environment']
  env={k:'synthetic' for k in ['LD_AUDIT','LD_DEBUG','LD_DEBUG_OUTPUT','LD_TRACE_LOADED_OBJECTS','CC','CC_x86_64_unknown_linux_gnu','RING_PREGENERATE_ASM','RING_OTHER','AR','TARGET_CC','CARGO_HOME','RUSTFLAGS','HTTPS_PROXY','PATH']}
  f(env)
  self.assertEqual(env,{'HTTPS_PROXY':'synthetic','PATH':'synthetic'})
if __name__=='__main__':unittest.main()
