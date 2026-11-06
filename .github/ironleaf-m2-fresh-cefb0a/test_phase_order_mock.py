import ast, unittest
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
if __name__=="__main__":unittest.main()
