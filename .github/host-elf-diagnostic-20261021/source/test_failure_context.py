"""SOURCE fixture models; UNRUN until ROOT allocates them. No host provider IO.
Only the three owned SHA-pinned source modules are loaded; all FD reads mocked.
"""
import hashlib
import json
from pathlib import Path
import stat
import sys
import types
import unittest
from unittest.mock import patch

HERE = Path(__file__).absolute().parent
manifest = json.loads((HERE/'MANIFEST.json').read_bytes())
pins = {row['path']:row for row in manifest['files']}
for filename in ('profile_contract.py', 'elf_inventory.py', 'host_python_collector.py'):
    raw = (HERE/filename).read_bytes()
    assert len(raw) == pins[filename]['bytes'] and hashlib.sha256(raw).hexdigest() == pins[filename]['sha256']
    name = filename[:-3]
    assert name not in sys.modules
    module = types.ModuleType(name); module.__file__ = str(HERE/filename)
    sys.modules[name] = module
    exec(compile(raw, module.__file__, 'exec'), module.__dict__)

producer = sys.modules['host_python_collector']
parser = sys.modules['elf_inventory']


def info(inode=44, size=4096):
    return types.SimpleNamespace(st_dev=1, st_ino=inode, st_mode=stat.S_IFREG|0o644,
        st_uid=0, st_gid=0, st_nlink=1, st_size=size, st_mtime_ns=100, st_ctime_ns=200)


def header():
    value = bytearray(64)
    value[:7] = b'\x7fELF\x02\x01\x01'
    value[16:18] = (1).to_bytes(2, 'little')  # ET_REL remains unsupported.
    value[18:20] = (62).to_bytes(2, 'little')
    value[20:24] = (1).to_bytes(4, 'little')
    return bytes(value)


def collector():
    value = object.__new__(producer.HostPythonCollector)
    value.entries=7;value.read_bytes=0;value.started=0;value.deadline=58;value.hard_deadline=60
    value._failed=False;value._diagnostic_failure_context=None
    value._parser=parser.parse_elf_reader
    return value


def invoke(value, original=None):
    original = info() if original is None else original
    return value._call(value._parse_elf_diagnostic, 9, original, original,
        '/usr/lib/python3.12/config-example/python.o', 'stdlib_file', 'stdlib', None, None)


class FailureContextModels(unittest.TestCase):
    def test_ET_REL_refusal_keeps_original_reason_and_one_charged_header(self):
        value=collector()
        with patch.object(producer.time,'monotonic',return_value=1), \
             patch.object(producer.os,'pread',return_value=header(),create=True) as read, \
             patch.object(producer.os,'fstat',return_value=info()), \
             patch.object(producer.os,'lstat',return_value=info()):
            with self.assertRaisesRegex(parser.ElfError,'unsupported_ELF_type_machine_or_flags'):
                invoke(value)
        context=value._diagnostic_failure_context
        self.assertEqual(read.call_count,1)
        self.assertEqual(value.read_bytes,64)
        self.assertEqual((context['e_type'],context['e_machine'],context['e_flags']),(1,62,0))
        self.assertEqual(bytes.fromhex(context['header_hex']),header())
        self.assertTrue(context['header_bound_to_current_name'])
        self.assertFalse(context['whole_file_hash_complete'])
        self.assertTrue(value._failed)

    def test_changed_name_is_unqualified_and_terminal_refusal_is_preserved(self):
        value=collector()
        with patch.object(producer.time,'monotonic',return_value=1), \
             patch.object(producer.os,'pread',return_value=header(),create=True), \
             patch.object(producer.os,'fstat',return_value=info()), \
             patch.object(producer.os,'lstat',return_value=info(inode=99)):
            with self.assertRaises(parser.ElfError):invoke(value)
            with self.assertRaisesRegex(producer.StopCollection,'collector_terminal_failure'):
                value._call(lambda: self.fail('terminal collector continued'))
        self.assertFalse(value._diagnostic_failure_context['file_bookends_equal'])
        self.assertFalse(value._diagnostic_failure_context['header_bound_to_current_name'])

    def test_preheader_size_refusal_does_not_add_a_diagnostic_read(self):
        value=collector();small=info(size=32)
        with patch.object(producer.time,'monotonic',return_value=1), \
             patch.object(producer.os,'pread',side_effect=AssertionError('extra body read'),create=True), \
             patch.object(producer.os,'fstat',return_value=small), \
             patch.object(producer.os,'lstat',return_value=small):
            with self.assertRaisesRegex(parser.ElfError,'ELF_byte_bound'):invoke(value,small)
        self.assertIsNone(value._diagnostic_failure_context['header_hex'])
        self.assertEqual(value.read_bytes,0)

    def test_original_aggregate_read_limit_precedes_header_read(self):
        value=collector();value.read_bytes=producer.MAX_READ-63
        with patch.object(producer.time,'monotonic',return_value=1), \
             patch.object(producer.os,'pread',side_effect=AssertionError('budget bypass'),create=True), \
             patch.object(producer.os,'fstat',return_value=info()), \
             patch.object(producer.os,'lstat',return_value=info()):
            with self.assertRaisesRegex(producer.StopCollection,'aggregate_read_budget'):invoke(value)
        self.assertEqual(value.read_bytes,producer.MAX_READ-63)
        self.assertIsNone(value._diagnostic_failure_context['header_hex'])

    def test_deadline_failure_context_does_not_reopen_or_observe_late_metadata(self):
        value=collector()
        def late(reader,size):
            reader(0,64);value.deadline=.5
            raise parser.ElfError('unsupported_ELF_type_machine_or_flags')
        value._parser=late
        with patch.object(producer.time,'monotonic',return_value=1), \
             patch.object(producer.os,'pread',return_value=header(),create=True), \
             patch.object(producer.os,'fstat',side_effect=AssertionError('late observation')), \
             patch.object(producer.os,'lstat',side_effect=AssertionError('late observation')):
            with self.assertRaises(parser.ElfError):invoke(value)
        context=value._diagnostic_failure_context
        self.assertEqual(context['header_bytes'],64)
        self.assertIsNone(context['identity_fd_after'])
        self.assertFalse(context['header_bound_to_current_name'])
        self.assertEqual(value.hard_deadline,60)


if __name__=='__main__':
    unittest.main(verbosity=2)
