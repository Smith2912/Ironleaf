"""Exactly two focused source/caller and pure outcome seam models. UNRUN.
Loads only this packet's pinned entry definitions; no run(), producer, provider I/O,
Docker, network, signals, JVM or prior model suite is executed.
"""
import ast
import hashlib
import json
from pathlib import Path
import types
import unittest

HERE = Path(__file__).absolute().parent


class EntryModels(unittest.TestCase):
    def test_source_pins_caller_and_bounds(self):
        manifest = json.loads((HERE/'MANIFEST.json').read_bytes())
        rows = {r['path']: r for r in manifest['files']}
        for name in ('profile_contract.py','elf_inventory.py','host_python_collector.py','diagnostic_entry.py'):
            raw=(HERE/name).read_bytes()
            self.assertEqual((len(raw),hashlib.sha256(raw).hexdigest()),(rows[name]['bytes'],rows[name]['sha256']))
        controls=sum(rows[n]['bytes'] for n in ('profile_contract.py','elf_inventory.py','host_python_collector.py','diagnostic_entry.py'))+(HERE/'MANIFEST.json').stat().st_size
        self.assertLessEqual(controls,131072)
        self.assertEqual(controls,manifest['limits']['actual_control_bytes_including_manifest'])
        source=(HERE/'diagnostic_entry.py').read_text()
        tree=ast.parse(source)
        functions={n.name:n for n in tree.body if isinstance(n,ast.FunctionDef)}
        proof=json.loads((HERE/'STATIC_SOURCE_PROOF.json').read_bytes())
        for name,digest in proof['old_reader_function_AST_SHA256'].items():
            self.assertEqual(hashlib.sha256(ast.dump(functions[name],include_attributes=False).encode()).hexdigest(),digest)
        assignments={n.targets[0].id:ast.literal_eval(n.value) for n in tree.body if isinstance(n,ast.Assign) and isinstance(n.targets[0],ast.Name) and n.targets[0].id.startswith('FUTURE_')}
        self.assertEqual(assignments['FUTURE_REQUIRED_IMPORTS'],manifest['future_required_imports'])
        self.assertEqual(assignments['FUTURE_WORKER_MANIFEST_SHA256'],manifest['future_worker_manifest_sha256'])
        run=functions['run'];calls=[n for n in ast.walk(run) if isinstance(n,ast.Call)]
        ctor=[n for n in calls if isinstance(n.func,ast.Attribute) and n.func.attr=='HostPythonCollector']
        self.assertEqual(len(ctor),1)
        keywords={n.arg:ast.unparse(n.value) for n in ctor[0].keywords}
        self.assertEqual(keywords['started_monotonic'],'STARTED')
        self.assertTrue(keywords['relocatable_parser'].endswith('.parse_relocatable_data_reader'))
        seam=functions['inspect_selected']
        attrs=[n.func.attr for n in ast.walk(seam) if isinstance(n,ast.Call) and isinstance(n.func,ast.Attribute)]
        self.assertEqual([a for a in attrs if a in ('inspect_docker_tool','inspect_python','live_mount_plan')],['inspect_docker_tool','inspect_python','live_mount_plan'])
        plans=[n for n in ast.walk(seam) if isinstance(n,ast.Call) and isinstance(n.func,ast.Attribute) and n.func.attr=='live_mount_plan']
        self.assertEqual(ast.literal_eval(plans[0].keywords[0].value),256)
        imports=[(n.module if isinstance(n,ast.ImportFrom) else a.name) for n in ast.walk(tree) if isinstance(n,(ast.Import,ast.ImportFrom)) for a in n.names]
        self.assertFalse(set(imports)&{'subprocess','socket','urllib.request','capture_engine','runtime_stage'})
        self.assertIn('reason[:4096]',source)
        self.assertNotIn('reason=str(failure)[:512]',source)
        self.assertIn('len(data) <= 65536',source)
        self.assertIn('CONTROL_READ_CAP = 131072',source)
        self.assertIn('0 < before.st_size <= 65536',source)
        flags={k.arg:ast.literal_eval(k.value) for n in ast.walk(run) if isinstance(n,ast.Call) and isinstance(n.func,ast.Name) and n.func.id=='dict' for k in n.keywords if k.arg in ('runtime_admitted','reference_attempt_started','controller_constructed','Docker_CLI_executed','vendor_staging_started','JVM_started')}
        self.assertEqual(len(flags),6)
        self.assertTrue(all(v is False for v in flags.values()))

    def test_pure_outcome_success_and_full_original_refusal(self):
        source=(HERE/'diagnostic_entry.py').read_bytes()
        entry=types.ModuleType('metadata_entry_model');entry.__file__=str(HERE/'diagnostic_entry.py')
        exec(compile(source,entry.__file__,'exec'),entry.__dict__)
        entry.tick=lambda:None  # No clock, signal or host collection in this seam.
        profile=dict(manifest_sha256='a'*64,spec_sha256='b'*64,files=[1,2],elf_objects=[1],stdlib_links_metadata_only=[1,2,3],stdlib_directories=[1],relocatable_data_certificates=[1])
        spec=object();events=[]
        class Collector:
            def inspect_docker_tool(self):events.append('tool_file_only')
            def inspect_python(self,received):
                self_test.assertIs(received,spec);events.append('inspect_python');return profile
        class ProfileError(ValueError):pass
        reason='stdlib_alias_escape '+('x'*(4096-len('stdlib_alias_escape ')))
        refusal=ProfileError(reason)
        class Contract:
            failure=refusal
            def live_mount_plan(self,p,s,*,provider_bind_budget):
                self_test.assertIs(p,profile);self_test.assertIs(s,spec)
                self_test.assertEqual(provider_bind_budget,256);events.append('plan')
                if self.failure is not None:raise self.failure
                return dict(provider_bind_count=7,provider_mountpoint_node_count=12)
        self_test=self;contract=Contract()
        result=dict(runtime_admitted=False,JVM_started=False,whole_runtime_readiness='NOT_READY_FOR_CAPTURE')
        try:entry.inspect_selected(Collector(),contract,spec,result)
        except ProfileError as error:
            self.assertIs(error,refusal);entry.record_failure(result,error)
        else:self.fail('Original refusal must propagate to the entry outcome')
        self.assertEqual(events,['tool_file_only','inspect_python','plan'])
        self.assertEqual(result['failure']['reason'],reason)
        self.assertEqual(result['failure']['reason_characters_omitted'],0)
        self.assertEqual(str(refusal),reason)
        self.assertEqual(result['profile_sha256'],'a'*64)
        self.assertEqual(result['counts']['stdlib_links'],3)
        self.assertFalse(result['alias_plan_passed'])
        self.assertEqual(result['phase'],'pure_live_mount_plan')
        events.clear();contract.failure=None
        success=dict(runtime_admitted=False,JVM_started=False,whole_runtime_readiness='NOT_READY_FOR_CAPTURE')
        entry.inspect_selected(Collector(),contract,spec,success)
        self.assertTrue(success['alias_plan_passed'])
        self.assertFalse(success['runtime_admitted']);self.assertFalse(success['JVM_started'])
        self.assertEqual(success['whole_runtime_readiness'],'NOT_READY_FOR_CAPTURE')
        self.assertEqual(len(entry.static_groups()),12)
        self.assertEqual(events,['tool_file_only','inspect_python','plan'])
        self.assertLess(len(json.dumps(success).encode()),65536)


if __name__=='__main__':
    unittest.main(verbosity=2)
