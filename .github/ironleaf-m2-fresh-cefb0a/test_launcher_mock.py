import hashlib
from pathlib import Path
import tempfile
import unittest
import subprocess
import sys
import os
import ast
from pinned_launcher import verify_bundle


class LauncherTests(unittest.TestCase):
    @unittest.skipUnless(hasattr(os, "O_NOFOLLOW") and hasattr(os, "O_NONBLOCK"), "requires POSIX open flags")
    def test_verify_then_reject_tamper_and_manifest_change(self):
        with tempfile.TemporaryDirectory() as root:
            root = Path(root)
            raw = b"original\n"
            (root / "component.py").write_bytes(raw)
            manifest = (hashlib.sha256(raw).hexdigest() + "  component.py\n").encode()
            (root / "BUNDLE_SHA256.txt").write_bytes(manifest)
            digest = hashlib.sha256(manifest).hexdigest()
            verify_bundle(root, digest, {"component.py"})
            (root / "component.py").write_bytes(b"modified\n")
            with self.assertRaises(ValueError):
                verify_bundle(root, digest, {"component.py"})
            (root / "BUNDLE_SHA256.txt").write_bytes(b"changed\n")
            with self.assertRaises(ValueError):
                verify_bundle(root, digest, {"component.py"})

    @unittest.skipUnless(hasattr(os, "O_NOFOLLOW") and hasattr(os, "O_NONBLOCK"), "requires POSIX open flags")
    def test_reject_duplicate_and_path_escape(self):
        for row in (b"0" * 64 + b"  ../x\n", b"0" * 64 + b"  a\n" + b"0" * 64 + b"  a\n"):
            with self.subTest(row=row), tempfile.TemporaryDirectory() as root:
                root = Path(root); (root / "BUNDLE_SHA256.txt").write_bytes(row)
                with self.assertRaises(ValueError):
                    verify_bundle(root, hashlib.sha256(row).hexdigest(), {"a"})

    @unittest.skipUnless(hasattr(os, "O_NOFOLLOW") and hasattr(os, "O_NONBLOCK"), "requires POSIX open flags")
    def test_reject_symlink_fifo_and_extra_entry(self):
        with tempfile.TemporaryDirectory() as root:
            root = Path(root)
            data = b"source\n"
            row = (hashlib.sha256(data).hexdigest() + "  a\n").encode()
            (root / "BUNDLE_SHA256.txt").write_bytes(row)
            digest = hashlib.sha256(row).hexdigest()
            (root / "a").write_bytes(data)
            (root / "extra.py").write_bytes(b"")
            with self.assertRaises(ValueError): verify_bundle(root, digest, {"a"})
            (root / "extra.py").unlink()
            (root / "a").unlink()
            (root / "a").symlink_to("BUNDLE_SHA256.txt")
            with self.assertRaises(OSError): verify_bundle(root, digest, {"a"})
            (root / "a").unlink()
            os.mkfifo(root / "a")
            with self.assertRaises(ValueError): verify_bundle(root, digest, {"a"})

    def test_direct_nonisolated_start_refuses_before_bundle(self):
        launcher = str(Path(__file__).with_name("pinned_launcher.py"))
        run = subprocess.run([sys.executable, launcher], stdout=subprocess.PIPE,
                             stderr=subprocess.PIPE, timeout=10)
        self.assertNotEqual(run.returncode, 0)
        self.assertIn(b"requires independently pinned Python with -I -S -B", run.stderr)

    def test_isolated_child_ignores_pythonpath_and_sitecustomize(self):
        with tempfile.TemporaryDirectory() as root:
            root = Path(root)
            marker = root / "started"
            (root / "sitecustomize.py").write_text("from pathlib import Path\nPath(%r).write_text('bad')\n" % str(marker))
            env = dict(os.environ, PYTHONPATH=str(root))
            run = subprocess.run([sys.executable, "-I", "-S", "-B", "-c", "print('ok')"],
                                 env=env, stdout=subprocess.PIPE, stderr=subprocess.PIPE, timeout=10)
            self.assertEqual(run.returncode, 0)
            self.assertEqual(run.stdout.strip(), b"ok")
            self.assertFalse(marker.exists())

    def test_supervisor_child_interpreter_flags_are_pinned_in_source(self):
        source = Path(__file__).with_name("qualify_nativefrontend26a5520.py").read_text(encoding="utf8")
        tree = ast.parse(source)
        lists = [n for n in ast.walk(tree) if isinstance(n, ast.List)]
        def isolated(seq):
            return (len(seq.elts) >= 4 and isinstance(seq.elts[0], ast.Attribute) and
                    isinstance(seq.elts[0].value, ast.Name) and seq.elts[0].value.id == "sys" and
                    seq.elts[0].attr == "executable" and
                    all(isinstance(item, ast.Constant) for item in seq.elts[1:4]) and
                    [item.value for item in seq.elts[1:4]] == ["-I", "-S", "-B"])
        children = [node for node in lists if node.elts and
                    isinstance(node.elts[0], ast.Attribute) and
                    isinstance(node.elts[0].value, ast.Name) and
                    node.elts[0].value.id == "sys" and node.elts[0].attr == "executable"]
        self.assertEqual(len(children), 4)
        self.assertTrue(all(isolated(node) for node in children))
        main = next(node for node in tree.body if isinstance(node, ast.FunctionDef) and node.name == "main")
        bounded = [node for node in ast.walk(main) if isinstance(node, ast.Call) and
                   isinstance(node.func, ast.Name) and node.func.id == "bounded" and
                   node.args and isinstance(node.args[0], ast.Constant) and
                   node.args[0].value == "supervision-models"]
        self.assertEqual(len(bounded), 1)
        self.assertTrue(isolated(bounded[0].args[1]))

    def test_workflow_launches_pinned_supervisor_with_isolated_python(self):
        workflow = (Path(__file__).parents[1] / "workflows" /
                    "ironleaf-m2-fresh-cefb0a-20261105.yml").read_text(encoding="utf8")
        self.assertEqual(workflow.count("python3 -I -S -B - <<'PYTHON'"), 1)
        self.assertEqual(workflow.count("runpy.run_path(str(p), run_name='__main__')"), 1)
        self.assertIn("hashlib.sha256(p.read_bytes()).hexdigest() ==", workflow)
        self.assertIn('name: Ironleaf E940 native remainder qualification',workflow)
        self.assertIn('branches: [codex/actions-native-model-fixtures-20261110]',workflow)


    def test_native_profile_is_pinned_and_strict_gate_is_last(self):
        import json
        folder=Path(__file__).parent
        profile=json.loads((folder/'focused_storage_cases.json').read_text())
        inventory=json.loads((folder/'source_inventory.json').read_text())
        self.assertEqual(profile['source'],inventory['source']);self.assertEqual(profile['tree'],inventory['tree'])
        self.assertEqual(len(profile['cases']),48)
        self.assertEqual([r["case"] for r in profile["cases"][38:42]], ['shared_frontend::tests::stable_context_reservation_preserves_missing_and_occupied_inputs', 'session_loop::admission_preparation_tests::structural_context_pair_retains_source_on_occupied_or_missing_plan', 'session_pipeline::shared_config_terminal::storage_tests::retained_context_identity_rejects_absent_or_distinct_owner', 'shared_alpha_owner::shared_model_api::declaration_projection_tests::declaration_requires_all_items_and_exact_present_menu'])
        self.assertEqual([r["case"] for r in profile["cases"][35:38]], ['launch::shared_selection_tests::alpha30_requires_explicit_shared_resume_and_preserves_fixed_caps', 'shared_frontend::tests::original_deadlines_preserve_selected_window_and_reject_overflow', 'session_loop::admission_preparation_tests::original_pre_auth_plan_binding_preserves_both_policy_windows_without_admission'])
        self.assertEqual([r["case"] for r in profile["cases"][26:35]], ['shared_frontend::tests::fatal_containment_primitive_retains_marker', 'shared_frontend::tests::fatal_containment_panic_retains_marker', 'shared_frontend::tests::play_cutoff_reserves_terminal_time_and_obeys_ready_limit', 'shared_frontend::tests::alpha_play_loop_uses_policy_budget_and_never_treats_exhaustion_as_success', 'shared_frontend::tests::qualified_shared_context_remains_refused', 'shared_frontend::tests::qualified_shared_startup_remains_refused_before_resources', 'shared_frontend::tests::startup_epoch_selection_refuses_fresh_root_profile_and_epoch_mismatch', 'session_loop::admission_preparation_tests::shared_native_type_combined_prehello_reservations_fit_512k', 'session_loop::tests::development_stop_in_configuration_closes_without_io_and_preserves_prior_refusal'])
        self.assertEqual(profile["cases"][42:47], [{'package': 'ironleaf-playtest-host', 'target': ['--lib', '--features', 'guarded-launch'], 'exe': 'ironleaf_playtest_host', 'case': 'guarded_startup::tests::profile_bound_arm_rejects_cross_profile_and_extra_fields', 'manifest': 'Cargo.toml'}, {'package': 'ironleaf-playtest-host', 'target': ['--lib', '--features', 'guarded-launch'], 'exe': 'ironleaf_playtest_host', 'case': 'guarded_startup::tests::control_lines_are_exact_and_nonce_is_attempt_local', 'manifest': 'Cargo.toml'}, {'package': 'ironleaf-playtest-host', 'target': ['--lib', '--features', 'guarded-launch'], 'exe': 'ironleaf_playtest_host', 'case': 'guarded_startup::tests::bounded_parsers_refuse_weak_or_unlimited_observations', 'manifest': 'Cargo.toml'}, {'package': 'ironleaf-playtest-host', 'target': ['--bin', 'ironleaf-playtest-supervisor'], 'exe': 'ironleaf_playtest_supervisor', 'case': 'profile_tests::shared_profile_requires_resume_and_builds_exact_worker_selection', 'manifest': 'Cargo.toml'}, {'package': 'ironleaf-playtest-host', 'target': ['--bin', 'ironleaf-playtest-controller', '--features', 'outer-controller'], 'exe': 'ironleaf_playtest_controller', 'case': 'lifecycle_profile_tests::selection_and_deadlines_are_bounded_without_extra_terminal_reserve', 'manifest': 'Cargo.toml'}])
        self.assertEqual(profile["cases"][47], {'package': 'ironleaf-playtest-host', 'target': ['--lib', '--features', 'native-http'], 'exe': 'ironleaf_playtest_host', 'case': 'session_loop::admission_preparation_tests::controlled_native_type_combined_prehello_reservations_fit_64k', 'manifest': 'Cargo.toml'})
        self.assertEqual(profile["cases"][32], {'package': 'ironleaf-playtest-host', 'target': ['--lib', '--features', 'native-http'], 'exe': 'ironleaf_playtest_host', 'case': 'shared_frontend::tests::startup_epoch_selection_refuses_fresh_root_profile_and_epoch_mismatch', 'manifest': 'Cargo.toml'})
        self.assertNotIn("shared_frontend::tests::fatal_containment_child_entry", [r["case"] for r in profile["cases"]])
        launcher=ast.parse((folder/'pinned_launcher.py').read_text())
        files=next(n.value for n in launcher.body if isinstance(n,ast.Assign) and any(isinstance(t,ast.Name) and t.id=='FILES' for t in n.targets))
        self.assertIn('focused_storage_cases.json',ast.literal_eval(files.args[0]))
        tree=ast.parse((folder/'qualify_nativefrontend26a5520.py').read_text())
        main=next(n for n in tree.body if isinstance(n,ast.FunctionDef) and n.name=='main')
        calls=sorted([n for n in ast.walk(main) if isinstance(n,ast.Call) and isinstance(n.func,ast.Name) and n.func.id=='bounded' and n.args and isinstance(n.args[0],ast.Constant)],key=lambda n:n.lineno)
        self.assertEqual([n.args[0].value for n in calls][-4:],['native-typecheck','native-storage-tests','entry-native-release-build','strict-native-feature-clippy'])
        args=calls[-1].args[1];self.assertIsInstance(args,ast.List)
        self.assertEqual([n.value for n in args.elts[-3:]],['--','-D','warnings'])
        for label in ('native-typecheck','strict-native-feature-clippy'):
            call=next(n for n in calls if n.args[0].value==label)
            flags=[n.value for n in call.args[1].elts if isinstance(n,ast.Constant)]
            self.assertIn('--lib',flags);self.assertIn('--bins',flags)
            self.assertEqual(flags[flags.index('--features')+1],'native-http,guarded-launch,outer-controller')
            self.assertTrue(all(flag in flags for flag in ('--locked','--offline','-j1')))
            self.assertNotIn('--all-features',flags)


if __name__ == "__main__":
    unittest.main()
