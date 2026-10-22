"""Explicit derivatives of pinned original console/probe/export source.
Pure source construction: no import of those modules, runtime or filesystem read.
The final owner pins both original inputs and generated output in the job packet.
"""
import ast
import base64
import hashlib
import json
import zlib

from capture_profile import require


RAW_EXPORT_PATHS = ("server.properties", "world/level.dat", "world/level.dat_old",
                    "world/data/minecraft/world_gen_settings.dat",
                    "world/dimensions/minecraft/overworld/region/r.0.0.mca", "console-transcript.jsonl")


def once(source, previous, following):
    require(source.count(previous) == 1, "derivative_exact_source_hunk")
    return source.replace(previous, following)


def runtime_probe(source, uid, gid, kind):
    require(kind in ("stage", "capture") and 0 < uid < 65536 and 0 < gid < 65536,
            "fixed_probe_derivative")
    roots = ({"/staging/archive": 64, "/staging/runtime": 192, "/staging/jar": 64}
             if kind == "stage" else {"/world": 112, "/exports": 16, "/tmp": 16})
    source = once(source, 'ROOTS = {"/world": 224 * MIB, "/exports": 128 * MIB, "/tmp": 16 * MIB}',
                  "ROOTS = " + repr({path: count * 1024 * 1024 for path, count in roots.items()}))
    source = once(source, 'path == "/tmp" else',
                  'path == ' + repr("/staging/runtime" if kind == "stage" else "/tmp") + ' else')
    source = once(source, 'info["uid"] == 1000', 'info["uid"] == ' + str(uid))
    source = once(source, 'os.getresuid() == (1000, 1000, 1000) and os.getresgid() == (1000, 1000, 1000)',
                  'os.getresuid() == ' + repr((uid, uid, uid)) + ' and os.getresgid() == ' + repr((gid, gid, gid)))
    source = once(source, 'return {"uid": 1000, "gid": 1000,',
                  'return {"uid": ' + str(uid) + ', "gid": ' + str(gid) + ',')
    if kind == "capture":
        source = once(source, "MEMORY = 2304 * MIB", "MEMORY = 1792 * MIB")
    # main() retains the old scratch-stress entry as historical source. It is
    # never called: our capsule invokes inspect_runtime() only, with no stress.
    return source


def capture_protocol(source):
    source = once(source, "EXPORT_CAP = 128 * MIB", "EXPORT_CAP = 16 * MIB")
    # Leave room for the complete6MiB transcript, manifest and TAR framing.
    # An oversized complete selected region refuses; no file/cell truncation.
    source = once(source, "RAW_CAP = 120 * MIB", "RAW_CAP = 12 * MIB")
    # Retained26.3 saves seed/options/dimensions as namespaced SavedData.
    # Preserve the original partial-evidence report if a selected file is absent;
    # downstream qualification must refuse missing effective-settings evidence.
    source = once(source, "FILE_COUNT = 4096",
                  "FILE_COUNT = 4096\nSELECTED_RAW_PATHS = " + repr(RAW_EXPORT_PATHS))
    source = once(source,
                  "selected = ('server.properties', 'world/level.dat', 'world/level.dat_old',\n"
                  "                'world/region/r.0.0.mca', 'console-transcript.jsonl')",
                  "selected = SELECTED_RAW_PATHS")
    source = once(source,
                "'unknown; retained properties/level.dat require later analysis'",
                "'unknown; retained properties/level.dat/world_gen_settings.dat require later analysis'")
    source = once(source,
                  "name == 'manifest.json' or name.startswith('raw/')",
                  "name == 'manifest.json' or name in {'raw/' + path for path in SELECTED_RAW_PATHS}")
    return once(source,
                "require(actual == manifest['raw_files'], 'tar_inventory_mismatch')",
                "require(actual == manifest['raw_files'], 'tar_inventory_mismatch')\n"
                "    missing = manifest.get('missing_raw_paths')\n"
                "    require(type(missing) is list and len(missing) <= len(SELECTED_RAW_PATHS)\n"
                "            and all(type(path) is str and path in SELECTED_RAW_PATHS for path in missing)\n"
                "            and len(set(missing)) == len(missing)\n"
                "            and set(actual) == {'raw/' + path for path in SELECTED_RAW_PATHS if path not in missing},\n"
                "            'tar_finite_selected_paths')")


def inner_console(source, uid):
    source = once(source, "info.st_uid == 1000", "info.st_uid == " + str(uid))
    return once(source, "('/reference-jdk', '/reference-artifact/server.jar')",
                "('/reference-jdk', '/reference-artifact')")


def acceptance(source, tree_digest, capture_path):
    require(len(tree_digest) == 64 and all(c in "0123456789abcdef" for c in tree_digest),
            "observed_JRE_tree_digest")
    require(capture_path.startswith("/") and ".." not in capture_path.split("/"),
            "owned_capture_path")
    source = once(source, "JDK_TREE = '9ddec1e587fccfc8dd5c483ad7000956a5fcd68caab1ead710ae3c5b7f91536c'",
                  "JDK_TREE = " + repr(tree_digest))
    return once(source, "CAPTURE = '/tmp/ironleaf-reference-capture-20261019'",
                "CAPTURE = " + repr(capture_path))


def capsule(modules, entry):
    """Sources come from the independently pinned packet, in dependency order.
    Directly preload only exact own modules; no filesystem package finder.
    """
    require(type(modules) is list and 1 <= len(modules) <= 12, "capsule_module_count")
    names = set()
    lines = ["import sys, types, hashlib, base64, zlib"]
    total = 0
    for name, source, digest in modules:
        require(type(name) is str and name.isidentifier() and name not in names
                and type(source) is str and hashlib.sha256(source.encode()).hexdigest() == digest,
                "capsule_source_pin")
        names.add(name)
        raw = source.encode()
        total += len(raw)
        require(len(raw) <= 65536 and total <= 262144, "bounded_uncompressed_own_sources")
        packed = base64.b85encode(zlib.compress(raw, 9)).decode("ascii")
        lines += ["_decoder=zlib.decompressobj()",
                  "_bytes=_decoder.decompress(base64.b85decode(" + repr(packed) + "),65537)",
                  "assert len(_bytes)<=65536 and _decoder.eof and not _decoder.unconsumed_tail and not _decoder.unused_data",
                  "assert hashlib.sha256(_bytes).hexdigest()==" + repr(digest),
                  "_source=_bytes.decode('utf-8')",
                  "_module=types.ModuleType(" + repr(name) + ")",
                  "sys.modules[" + repr(name) + "]=_module",
                  "exec(compile(_source," + repr("<pinned:" + name + ">") + ",'exec'),_module.__dict__)"]
    require(type(entry) is str and len(entry.encode()) <= 8192, "capsule_entry_bound")
    lines.append(entry)
    text = "\n".join(lines)
    require(len(text.encode()) <= 96 * 1024, "capsule_argv_source_cap")
    return ["/usr/bin/python3.12", "-I", "-S", "-B", "-c", text]


def canonical(value):
    return json.dumps(value, sort_keys=True, separators=(",", ":"), ensure_ascii=True,
                      allow_nan=False).encode()


def source_row(name, source):
    return (name, source, hashlib.sha256(source.encode()).hexdigest())


def capture_clock(stage_source):
    """Reuse only exact finite clock definitions, without the unused HTTP/TAR code.
    Dependency extraction is source/AST data work; it never imports the stager.
    """
    tree = ast.parse(stage_source)
    wanted = ("Refused", "require", "tick", "hard_deadline")
    rows = [node for node in tree.body if isinstance(node, (ast.ClassDef, ast.FunctionDef))
            and node.name in wanted]
    require([node.name for node in rows] == list(wanted), "exact_stager_clock_definitions")
    lines = stage_source.splitlines(keepends=True)
    pieces = ["from contextlib import contextmanager\nimport math, signal, time\n",
              "JRE_NAME='jdk-25.0.4.1+1-jre'\n",
              "JRE_SHA256='1731a34baadec5479258ea0202e4d5d865d2efeee60cb0c7d7eb056fe96ca219'\n"]
    for node in rows:
        start = min([node.lineno] + [item.lineno for item in getattr(node, "decorator_list", [])])
        pieces.append("".join(lines[start - 1:node.end_lineno]) + "\n")
    return "".join(pieces)
