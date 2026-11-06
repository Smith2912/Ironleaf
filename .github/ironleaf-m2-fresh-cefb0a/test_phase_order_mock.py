import ast, hashlib, json, unittest
from unittest import mock
import qualify_nativefrontend26a5520 as supervisor
from pathlib import Path

class PhaseOrderTests(unittest.TestCase):
 def test_check_focused_clippy_format_and_pass_after_loop(self):
  tree=ast.parse(Path(__file__).with_name("qualify_nativefrontend26a5520.py").read_text())
  main=next(x for x in tree.body if isinstance(x,ast.FunctionDef) and x.name=="main")
  assignments=[x for x in ast.walk(main) if isinstance(x,ast.Assign) and any(isinstance(t,ast.Name) and t.id=="checks" for t in x.targets)]
  self.assertEqual(len(assignments),1)
  labels=[ast.literal_eval(item.elts[0]) for item in assignments[0].value.elts]
  self.assertEqual(labels,["storage-check","integration-feature-check","focused-tests","storage-clippy","storage-format"])
  pass_nodes=[x for x in ast.walk(main) if isinstance(x,ast.Assign) and any(isinstance(t,ast.Name) and t.id=="status" for t in x.targets) and isinstance(x.value,ast.Constant) and x.value.value=="PASS"]
  self.assertEqual(len(pass_nodes),1)
  loop=next(x for x in ast.walk(main) if isinstance(x,ast.For) and isinstance(x.iter,ast.Name) and x.iter.id=="checks")
  self.assertGreater(pass_nodes[0].lineno,loop.end_lineno)
 def test_bookend_census_matches_unique_source_inventory(self):
  root=Path(__file__).parent
  manifest=json.loads((root/"source_inventory.json").read_text())
  paths=[entry["path"] for entry in manifest["entries"]]
  self.assertEqual(len(paths),len(set(paths)))
  tree=ast.parse((root/"qualify_nativefrontend26a5520.py").read_text())
  bookend=next(n for n in tree.body if isinstance(n,ast.FunctionDef) and n.name=="bookend")
  checks=[n for n in ast.walk(bookend) if isinstance(n,ast.Call) and isinstance(n.func,ast.Name) and n.func.id=="require" and len(n.args)>1 and isinstance(n.args[1],ast.Constant) and n.args[1].value=="source inventory count/duplicates"]
  self.assertEqual(len(checks),1)
  compare=checks[0].args[0]
  self.assertIsInstance(compare,ast.Compare)
  self.assertEqual(len(compare.ops),2)
  self.assertTrue(all(isinstance(op,ast.Eq) for op in compare.ops))
  self.assertEqual(ast.literal_eval(compare.comparators[-1]),len(paths))
 def test_all_affected_files_match_pinned_inventory(self):
  root=Path(__file__).parent
  manifest=json.loads((root/"source_inventory.json").read_text())
  entries=manifest["entries"]
  by_path={entry["path"]:entry["sha256"] for entry in entries}
  self.assertEqual(len(by_path),len(entries))
  expected=set(('crates/ironleaf-host/Cargo.toml', 'crates/ironleaf-host/src/candidate_chunk.rs', 'crates/ironleaf-host/src/configuration_only_core_tests.rs', 'crates/ironleaf-host/src/controlled_bootstrap_custody_tests.rs', 'crates/ironleaf-host/src/diagnostic_connection.rs', 'crates/ironleaf-host/tests/candidate_bootstrap.rs', 'crates/ironleaf-integration/Cargo.toml', 'crates/ironleaf-integration/src/lib.rs', 'crates/ironleaf-integration/src/loading_chunk.rs', 'crates/ironleaf-integration/src/shared_alpha_owner.rs', 'crates/ironleaf-integration/src/shared_association.rs', 'crates/ironleaf-integration/src/shared_model_api.rs', 'crates/ironleaf-integration/src/shared_motion.rs', 'crates/ironleaf-integration/src/shared_motion_tests.rs', 'crates/ironleaf-host/src/candidate_bootstrap.rs', 'crates/ironleaf-integration/src/loading_join.rs'))
  tree=ast.parse((root/"qualify_nativefrontend26a5520.py").read_text())
  assignments=[n for n in tree.body if isinstance(n,ast.Assign) and any(isinstance(t,ast.Name) and t.id=="FILES" for t in n.targets)]
  self.assertEqual(len(assignments),1)
  literal=assignments[0].value
  self.assertIsInstance(literal,ast.Dict)
  keys=[ast.literal_eval(k) for k in literal.keys]
  self.assertEqual(len(keys),len(set(keys)))
  def matches(files):
   return set(files)==expected and all(path in by_path and by_path[path] == sha for path,sha in files.items())
  self.assertTrue(matches(supervisor.FILES))
  stale=dict(supervisor.FILES)
  for name in ("shared_alpha_owner.rs", "shared_model_api.rs", "shared_motion_tests.rs"):
   path="crates/ironleaf-integration/src/"+name
   stale[path]="0" * 64
  self.assertFalse(matches(stale))
  # Execute the actual pre-phase FILES loop with in-memory source bytes.
  main=next(n for n in tree.body if isinstance(n,ast.FunctionDef) and n.name=="main")
  loop=next(n for n in ast.walk(main) if isinstance(n,ast.For) and isinstance(n.iter,ast.Call) and isinstance(n.iter.func,ast.Attribute) and isinstance(n.iter.func.value,ast.Name) and n.iter.func.value.id=="FILES")
  class Source:
   def __truediv__(self,path):
    class Entry:
     def read_bytes(self): return path.encode()
    return Entry()
  class Digest:
   def sha256(self,data):
    class Value:
     def hexdigest(self): return by_path[data.decode()]
    return Value()
  code=compile(ast.fix_missing_locations(ast.Module(body=[loop],type_ignores=[])),"<actual-affected-loop>","exec")
  def perform(files):
   exec(code,{"FILES":files,"SOURCE":Source(),"hashlib":Digest(),"require":supervisor.require})
  perform(supervisor.FILES)
  with self.assertRaisesRegex(RuntimeError,"affected SHA mismatch"): perform(stale)
  missing=dict(supervisor.FILES); missing.pop(next(iter(missing)))
  self.assertFalse(matches(missing))
  extra=dict(supervisor.FILES); extra["nonexistent/path"]="0" * 64
  self.assertFalse(matches(extra))
 def test_actual_bookend_accepts_pinned_count_and_refuses_stale_count(self):
  data=b"synthetic source blob"
  oid=hashlib.sha1(b"blob "+str(len(data)).encode()+b"\0"+data).hexdigest()
  sha=hashlib.sha256(data).hexdigest()
  entries=[{"path":f"item-{i}","sha256":sha} for i in range(1487)]
  class FakePath:
   def __init__(self,*_): pass
   def with_name(self,_): return self
   def __truediv__(self,_): return self
   def is_symlink(self): return False
   def read_bytes(self): return data
  def perform(count):
   rows=[f"100644 blob {oid}\titem-{i}".encode() for i in range(count)]
   manifest=json.dumps({"source":supervisor.COMMIT,"tree":supervisor.TREE,"entries":entries[:count]}).encode()
   class ManifestPath(FakePath):
    def read_bytes(self): return manifest
   def git(args,**_):
    if "rev-parse" in args: return (supervisor.TREE if "HEAD^{tree}" in args else supervisor.COMMIT).encode()
    if "status" in args: return b""
    if "ls-tree" in args: return b"\0".join(rows)+b"\0"
    raise AssertionError(args)
   with mock.patch.object(supervisor,"SOURCE",FakePath()),mock.patch.object(supervisor,"Path",ManifestPath),mock.patch.object(supervisor.subprocess,"check_output",side_effect=git):
    return supervisor.bookend()
  self.assertEqual(len(perform(1487)),1487)
  with self.assertRaisesRegex(RuntimeError,"source inventory count/duplicates"): perform(1477)
if __name__=="__main__":unittest.main()
