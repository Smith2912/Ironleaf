"""Original inert API; separate approval required."""
import ast, hashlib, io, json, os
from pathlib import Path
import re, selectors, stat, struct, subprocess, time, zipfile, zlib

PREP = Path('/tmp/ironleaf-reference-v5c2-preparation-20261020-root01')
JOB = PREP / 'authlib-static-inspection-20261020-root01'
ROOTS = tuple(Path('/tmp')/name for name in (
    'ironleaf-reference-v5-actual-20261020',
    'ironleaf-reference-v5b-preparation-20261020-root01',
    'ironleaf-reference-v5c-preparation-20261020-root01')) + (PREP,)
JAR = Path('/workspace/ironleaf-vanilla-reference-26-3-20261019/server.jar')
JDK = Path('/workspace/tooling/temurin25')
DOCKER = '/usr/local/bin/docker'
SOCKET = '--host=unix:///var/run/docker.sock'
IMAGE = 'sha256:ce3ff9524414289fc922d9d5dc1de87abc77a39ff2ff5007435839f2af1d7569'
DIGEST = 'python@sha256:70729b46c69b4f1e97c4822c1af3df53a1476cf5ddc6c087c0c10bc3a5678c2f'
ENTRY = 'META-INF/libraries/com/mojang/authlib/10.0.77/authlib-10.0.77.jar'
PARENT = 'd052f14d7a173734fba553711e5b570162e2f2a313267ee31a21b975a679be64'
PAYLOAD = '27b5f26078a4ed80f41fe64dca108b6519e229dfd095238a9e663e9ce113eec2'
TOOL = '7c9adcc28e3bd319cfcb51a23d3e30d7167cd571ae655be4a250800d29a04590'
TREE = '9ddec1e587fccfc8dd5c483ad7000956a5fcd68caab1ead710ae3c5b7f91536c'
CLASSES = ('com/mojang/authlib/services/MinecraftServicesDiscoveryService.class',
           'com/mojang/authlib/services/RetryableFetch$1.class')
TARGETS = (('com.mojang.authlib.services.MinecraftServicesDiscoveryService', 'createDiscoverySupplier'),
           ('com.mojang.authlib.services.MinecraftServicesDiscoveryService', 'lambda$createDiscoverySupplier$1'),
           ('com.mojang.authlib.services.RetryableFetch$1', 'run'))
FORMAT = '{"Id":{{json .Id}},"Name":{{json .Name}},"State":{{json .State}},"Config":{{json .Config}},"HostConfig":{{json .HostConfig}},"Mounts":{{json .Mounts}}}'
LABEL = 'io.ironleaf.authlib-static'
CLEARED = ('JAVA_TOOL_OPTIONS _JAVA_OPTIONS JDK_JAVA_OPTIONS JDK_JAVAC_OPTIONS '
           'CLASSPATH JAVA_OPTS JAVAP_OPTS JAVAC_OPTS LD_PRELOAD LD_AUDIT '
           'LD_LIBRARY_PATH GLIBC_TUNABLES').split()
ENVIRONMENT = dict.fromkeys(CLEARED, '') | {'JAVA_HOME': '/reference-jdk', 'JDK_HOME': '/reference-jdk'}
CAP, PREP_CAP = 262144, 458752
OPTIONS = ['-J-Xms16m', '-J-Xmx128m', '-J-XX:ActiveProcessorCount=2',
           '-J-XX:+UseSerialGC', '-J-XX:CompressedClassSpaceSize=64m',
           '-J-XX:ReservedCodeCacheSize=64m', '-p', '-c', '-s', '-l']

class Refusal(ValueError):
    pass
def need(ok, code):
    if not ok:
        raise Refusal(code)
def digest(data):
    return hashlib.sha256(data).hexdigest()
def encode(value):
    return (json.dumps(value, ensure_ascii=True, sort_keys=True) + '\n').encode('ascii')
def unique(pairs):
    result = {}
    for key, value in pairs:
        need(key not in result, 'duplicate_json_key')
        result[key] = value
    return result
def parse(data):
    return json.loads(data, object_pairs_hook=unique,
        parse_constant=lambda value: (_ for _ in ()).throw(Refusal('json_nonfinite')))
def stamp(info):
    return (info.st_dev, info.st_ino, info.st_mode, info.st_nlink,
        info.st_uid, info.st_size, info.st_mtime_ns, info.st_ctime_ns)

_reviewed_tree = None
def reviewed_io(namespace, names):
    global _reviewed_tree
    if _reviewed_tree is None:
        path = PREP/'actual_preflight-v5c2.py'
        info = path.lstat()
        need(stat.S_ISREG(info.st_mode) and info.st_nlink == 1 and info.st_size == 14559, 'IO_source_shape')
        raw = path.read_bytes()
        need(stamp(info) == stamp(path.lstat()) and digest(raw) ==
        '6f876c467b24223bd9cbe796d57bd1415962bad9d0e27a17dbf662e287798334', 'IO_source_pin')
        _reviewed_tree = ast.parse(raw)
    nodes = [n for n in _reviewed_tree.body if isinstance(n, ast.FunctionDef) and n.name in names]
    need({n.name for n in nodes} == set(names), 'IO_source_symbols')
    nodes = ast.parse(ast.unparse(ast.Module(body=nodes, type_ignores=[]))).body
    edits = 0
    for node in ast.walk(ast.Module(body=nodes, type_ignores=[])):
        if isinstance(node, ast.Assign) and len(node.targets) == 1 and isinstance(node.targets[0], ast.Name) and node.targets[0].id == 'remaining':
            value = node.value
            if isinstance(value, ast.BinOp) and isinstance(value.left, ast.Name) and value.left.id == 'CAPTURE_CAP':
                node.value = ast.parse("min(CAPTURE_CAP-sum(len(v) for v in streams.values()), 4096-len(streams['stderr']) if key.data=='stderr' else CAPTURE_CAP)", mode='eval').body
                edits += 1
    need(edits == int('capture_metadata_cli' in names), 'capture_stderr_guard_binding')
    exec(compile(ast.fix_missing_locations(ast.Module(body=nodes, type_ignores=[])), '<pinned-original-IO-functions>', 'exec'), namespace)
    return namespace
def ordinary(path, cap, pin=None, size=None):
    path = Path(path)
    for parent in list(path.parents)[::-1]:
        need(stat.S_ISDIR(parent.lstat().st_mode), 'ancestor_link')
    ns = reviewed_io(dict(globals()), ('read',))
    data = ns['read'](path, pin, cap)[0]
    need(size is None or len(data) == size, 'file_size')
    return data
def ledger():
    ns = dict(globals(), PREPARATION_ROOTS=ROOTS, METADATA_CAP=PREP_CAP)
    return reviewed_io(ns, ('metadata_used',))['metadata_used']()
def store(path, data, cap):
    need(len(data) <= cap and ledger() + len(data) <= PREP_CAP, 'write_budget')
    fd = os.open(path, os.O_WRONLY | os.O_CREAT | os.O_EXCL | os.O_NOFOLLOW, 0o400)
    with os.fdopen(fd, 'wb') as stream:
        stream.write(data)
        stream.flush()
        os.fsync(stream.fileno())
    need(ordinary(path, cap, digest(data)) == data, 'write_readback')
def directory(data, count_cap, central_cap):
    need(len(data) >= 22, 'zip_short')
    offset = data.rfind(b'PK\x05\x06', max(0, len(data) - 65557))
    need(offset >= 0 and offset + 22 <= len(data), 'zip_eocd')
    _, disk, cd_disk, local_n, n, size, start, comment = struct.unpack_from('<4s4H2IH', data, offset)
    need(offset + 22 + comment == len(data) and disk == cd_disk == 0 and
         n == local_n and n != 65535 and size != 0xffffffff and
         start != 0xffffffff and n <= count_cap and size <= central_cap and
         start + size == offset and data[max(0, offset-20):offset-16] != b'PK\x06\x07',
         'zip_directory_bounds')
    with zipfile.ZipFile(io.BytesIO(data)) as archive:
        infos = archive.infolist()
    need(len(infos) == n and len({row.filename for row in infos}) == n, 'zip_duplicate')
    for row in infos:
        name = row.filename
        need(name and not name.startswith('/') and '\\' not in name and
        '\0' not in name and '..' not in name.split('/') and
        not row.flag_bits & 1 and not stat.S_ISLNK(row.external_attr >> 16),
        'zip_entry_shape')
        extra, pos = row.extra, 0
        while pos < len(extra):
            need(pos + 4 <= len(extra), 'zip_extra')
            tag, length = struct.unpack_from('<HH', extra, pos)
            need(tag != 1 and pos + 4 + length <= len(extra), 'zip64_or_extra')
            pos += 4 + length
    return {row.filename: row for row in infos}, start
def inflate(data, method, length, crc):
    need(method in (0, 8) and 0 <= length <= 152645, 'inflate_shape')
    if method == 8:
        dec = zlib.decompressobj(-15)
        raw = dec.decompress(data, length + 1)
        need(dec.eof and not dec.unused_data and not dec.unconsumed_tail, 'deflate_eof_tail')
    else:
        raw = data
    need(len(raw) == length and zlib.crc32(raw) & 0xffffffff == crc, 'inflate_size_crc')
    return raw
def member(data, rows, central, name, cap, compressed_pin=None):
    need(name in rows, 'zip_selected_missing')
    row = rows[name]
    need(not row.is_dir() and row.file_size <= cap and row.compress_size <= 1048576,
         'zip_selected_cap')
    pos = row.header_offset
    need(0 <= pos and pos + 30 <= central, 'local_header_bounds')
    signature, _, flags, method, _, _, crc, cs, us, nl, xl = struct.unpack_from('<4s5H3I2H', data, pos)
    start = pos + 30
    need(signature == b'PK\x03\x04' and flags == row.flag_bits and method == row.compress_type and
         data[start:start+nl] == name.encode('utf8') and start+nl+xl+row.compress_size <= central,
         'local_header_identity')
    need((flags & 8 and (crc, cs, us) in ((0, 0, 0), (row.CRC, row.compress_size, row.file_size))) or
         (not flags & 8 and (crc, cs, us) == (row.CRC, row.compress_size, row.file_size)),
         'local_header_sizes')
    payload = data[start+nl+xl:start+nl+xl+row.compress_size]
    need(compressed_pin is None or digest(payload) == compressed_pin, 'compressed_identity')
    return inflate(payload, method, row.file_size, row.CRC)
def inputs():
    parent = ordinary(JAR, 62294556, PARENT, 62294556)
    rows, central = directory(parent, 5000, 8388608)
    row = rows.get(ENTRY)
    need(row is not None and (row.header_offset, row.compress_size, row.file_size,
         row.compress_type, row.flag_bits, row.CRC) == (5552180, 133844, 152645, 8, 2048, 0xd708da67),
         'pinned_nested_metadata')
    library = member(parent, rows, central, ENTRY, 152645, PAYLOAD)
    nested, cd = directory(library, 5000, 131072)
    classes = {name.rsplit('/', 1)[1]: member(library, nested, cd, name, 32768)
        for name in CLASSES}
    need(sum(map(len, classes.values())) <= 49152 and
         all(value.startswith(b'\xca\xfe\xba\xbe') for value in classes.values()), 'class_input_cap')
    return classes, {'parent_sha256': PARENT, 'raw_library_sha256': digest(library),
        'classes': {name: {'bytes': len(raw), 'sha256': digest(raw)}
        for name, raw in classes.items()}}
def project(data):
    text = data.decode('utf8', errors='strict')
    need(len(data) <= CAP, 'raw_projection_cap')
    blocks, current_class, key, block = {}, None, None, []
    def finish():
        if key is not None:
            blocks.setdefault(key, []).append(''.join(block))
    for line in text.splitlines(True):
        match = re.match(r'^(?:(?:public|final|abstract) )*(?:class|interface) ([\w.$]+)', line)
        if match:
            finish()
            current_class, key, block = match[1], None, []
        elif line.startswith('  ') and not line.startswith('   ') and line.rstrip().endswith(';'):
            finish()
            header = line.strip()
            name = header.split('(', 1)[0].split()[-1] if '(' in header else None
            key, block = (current_class, name) if name is not None else None, [line]
        elif line.strip() == '}':
            finish()
            key, block = None, []
        elif key is not None:
            block.append(line)
    finish()
    selected, missing = [], []
    for target in TARGETS:
        found = blocks.get(target, [])
        need(len(found) <= 1, 'ambiguous_method_selector')
        if not found:
            missing.append(list(target))
            continue
        body = found[0]
        need(len(re.findall(r'^\s+descriptor:', body, re.M)) == 1, 'descriptor_missing_or_duplicate')
        selected.append({'class': target[0], 'method': target[1], 'body': body,
        'sha256': digest(body.encode('utf8'))})
    output = encode({'selected': selected, 'missing': missing})
    need(len(selected) <= 3 and len(output) <= 16384, 'projected_output_cap')
    return output, [{'class': row['class'], 'method': row['method'],
        'bytes': len(row['body'].encode('utf8')), 'sha256': row['sha256']}
        for row in selected], missing
def capture_cli(argv, clock, work_end, end, adapters=None):
    records = []
    ns = dict(globals(), CAPTURE_CAP=CAP, METADATA_CAP=1048576,
        FINAL_RECEIPT_RESERVE=16384, metadata_used=lambda: 0,
        out=JOB/'UNWRITTEN_RAW_CAPTURE', sha=digest,
        cli_deadlines=lambda now: (min(now+4, work_end), min(now+5, end)),
        write=lambda name, record: records.append(record),
        time=type('Clock', (), {'monotonic': staticmethod(clock)}))
    if adapters:
        ns.update(adapters)
    ns = reviewed_io(ns, ('capture_metadata_cli',))
    error = None
    try:
        record, stdout, stderr = ns['capture_metadata_cli'](argv,
        {'PATH': '/usr/local/bin:/usr/bin:/bin', 'HOME': '/tmp', 'LANG': 'C', 'LC_ALL': 'C'},
        'image-response-v5b.json')
    except BaseException as value:
        error = type(value).__name__
        record = records[-1] if records else {'capture_errors': [{'type': error}]}
        stdout = bytes.fromhex(record.get('stdout', {}).get('raw_hex', ''))
        stderr = bytes.fromhex(record.get('stderr', {}).get('raw_hex', ''))
    summary = {k: v for k, v in record.items() if k not in ('stdout', 'stderr')}
    summary['streams'] = {name: {k: v for k, v in record.get(name, {}).items() if k != 'raw_hex'}
        for name in ('stdout', 'stderr')}
    summary['status'] = 'CAPTURED' if error is None else 'REFUSED'
    summary['adapter_error'] = error
    return summary, stdout, stderr
def absent(name, code, stdout, stderr):
    return (type(code) is int and code == 1 and not stdout.strip() and
        stderr.decode('ascii', errors='strict').strip() in
        tuple(prefix + desc + name for prefix in ('Error: ', 'Error response from daemon: ')
        for desc in ('No such container: ', 'No such object: ')))
def owned(row, name, labels, cid=None):
    need(row['Name'] == '/' + name and row['Config']['Labels'] == labels and
         re.fullmatch('[0-9a-f]{64}', row['Id']) is not None and
         (cid is None or row['Id'] == cid), 'container_ownership')
def cleanup(engine, name, labels, cid):
    row = engine.inspect(cid or name, True)
    if row is None:
        return {'absence_verified': True, 'removed': False}
    owned(row, name, labels, cid)
    cid = row['Id']
    if row['State'].get('Running'):
        engine.call(['stop', '--timeout=1', cid], True)
    row = engine.inspect(cid, True)
    need(row is not None, 'cleanup_terminal_missing')
    owned(row, name, labels, cid)
    need(row['State']['Status'] in ('created', 'exited') and row['State']['Pid'] == 0 and
         not row['State']['Running'], 'cleanup_not_terminal')
    engine.call(['rm', cid], True)
    need(engine.inspect(cid, True) is None, 'cleanup_absence')
    return {'cid': cid, 'removed': True, 'absence_verified': True}

class Engine:
    def __init__(self, start, clock=time.monotonic):
        self.clock, self.work_end, self.end = clock, start + 24, start + 30
        self.records = []
    def call(self, args, clean=False):
        stop = self.end - 1 if clean else self.work_end
        now = self.clock()
        if now >= stop-.2:
            self.records.append({'argv': args, 'status': 'NOT_LAUNCHED', 'deadline': stop, 'observed': now})
            raise Refusal('launch_deadline')
        record, out, err = capture_cli([DOCKER, SOCKET] + args, self.clock,
        min(stop-.2, now+3), min(stop, now+4))
        self.records.append({'argv': args, **record})
        need(record['status'] == 'CAPTURED', 'bounded_Docker_capture')
        return record.get('returncode'), out, err
    def inspect(self, name, clean=False):
        code, out, err = self.call(['container', 'inspect', '--format', FORMAT, name], clean)
        if code:
            need(absent(name, code, out, err), 'container_absence_unknown')
            return None
        need(not err.strip(), 'inspect_stderr')
        return parse(out)
def specification(token):
    name = 'ironleaf-authlib-static-' + token
    labels = {LABEL+'.owner': token, LABEL+'.purpose': 'authlib-static-inspection-v1'}
    argv = OPTIONS + ['/inspect/classes/'+Path(name).name for name in CLASSES]
    flags = ['--name='+name, '--user=1000:1000', '--read-only', '--network=none', '--cpus=2',
        '--memory=2415919104', '--memory-swap=2415919104', '--pids-limit=64',
        '--ulimit=nofile=128:128', '--cap-drop=ALL', '--security-opt=no-new-privileges',
        '--cgroupns=private', '--ipc=private', '--restart=no',
        '--tmpfs=/tmp:rw,exec,nosuid,nodev,size=16777216,mode=0700,uid=1000,gid=1000',
        '--entrypoint=/reference-jdk/bin/javap']
    flags += ['--label='+key+'='+value for key, value in labels.items()]
    flags += ['--env='+key+'='+value for key, value in ENVIRONMENT.items()]
    for source, target in ((JDK, '/reference-jdk'), (JOB/'classes', '/inspect/classes')):
        flags.append('--mount=type=bind,source='+str(source)+',target='+target+
        ',readonly,bind-recursive=disabled,bind-propagation=rprivate')
    return name, labels, argv, ['create'] + flags + [IMAGE] + argv
def configuration(row, name, labels, cid, argv):
    owned(row, name, labels, cid)
    config, host = row['Config'], row['HostConfig']
    for key, expected in ENVIRONMENT.items():
        found = [item.split('=', 1)[1] for item in config.get('Env', []) if item.startswith(key+'=')]
        need(found == [expected], 'container_environment')
    wanted = {'NanoCpus': 2000000000, 'Memory': 2415919104, 'MemorySwap': 2415919104,
        'PidsLimit': 64, 'ReadonlyRootfs': True, 'NetworkMode': 'none', 'CapDrop': ['ALL'],
        'CgroupnsMode': 'private', 'PidMode': '', 'IpcMode': 'private'}
    need(all(type(host.get(k)) is type(v) and host.get(k) == v for k, v in wanted.items()),
         'resource_configuration')
    need(config['Image'] == IMAGE and config['User'] == '1000:1000' and
         config['Entrypoint'] == ['/reference-jdk/bin/javap'] and config['Cmd'] == argv and
         config.get('Tty') is False and not config.get('ExposedPorts') and
         not host.get('PortBindings') and host['RestartPolicy']['Name'] == 'no' and
         'no-new-privileges' in host['SecurityOpt'], 'command_configuration')
    need(host['Tmpfs'] == {'/tmp': 'rw,exec,nosuid,nodev,size=16777216,mode=0700,uid=1000,gid=1000'} and
         any(x['Name'] == 'nofile' and x['Soft'] == x['Hard'] == 128 for x in host['Ulimits']),
         'tmp_or_FD')
    binds = [x for x in row['Mounts'] if x['Type'] == 'bind']
    need(len(binds) == 2 and {(x['Source'], x['Destination']) for x in binds} ==
         {(str(JDK), '/reference-jdk'), (str(JOB/'classes'), '/inspect/classes')} and
         all(x['RW'] is False and x['Propagation'] == 'rprivate' for x in binds), 'readonly_binds')
def supervise(engine, token):
    name, labels, argv, create = specification(token)
    report, attempted, cid, projection = {'status': 'REFUSED'}, False, None, b''
    try:
        code, out, err = engine.call(['image', 'inspect', '--format',
        '{"Id":{{json .Id}},"RepoDigests":{{json .RepoDigests}}}', IMAGE])
        image = parse(out)
        need(code == 0 and not err.strip() and image['Id'] == IMAGE and
        DIGEST in image['RepoDigests'], 'image_identity')
        need(engine.inspect(name) is None, 'name_collision')
        attempted = True
        code, out, err = engine.call(create)
        value = out.decode('ascii').strip()
        need(code == 0 and not err.strip() and re.fullmatch('[0-9a-f]{64}', value), 'create_reply')
        cid = value
        configuration(engine.inspect(cid), name, labels, cid, argv)
        code, out, err = engine.call(['start', '--attach', cid])
        need(code == 0 and not err, 'javap_exit_or_stderr')
        row = engine.inspect(cid)
        owned(row, name, labels, cid)
        need(row['State']['Status'] == 'exited' and row['State']['ExitCode'] == 0 and
        row['State']['Pid'] == 0 and row['State']['OOMKilled'] is False, 'analysis_terminal')
        projection, methods, missing = project(out)
        report.update(status='PROJECTED', methods=methods, missing=missing,
        opaque_stdout_bytes=len(out), opaque_stdout_sha256=digest(out))
    except BaseException as error:
        report['error'] = str(error) if isinstance(error, Refusal) else type(error).__name__
    finally:
        if attempted:
            try:
                report['cleanup'] = cleanup(engine, name, labels, cid)
            except BaseException as error:
                report.update(status='REFUSED', cleanup={'unresolved': True,
        'error': str(error) if isinstance(error, Refusal) else type(error).__name__})
        report['calls'] = engine.records
    return report, projection if report['status'] == 'PROJECTED' else b''
def allocation(raw, expected, source_hash, now):
    need(digest(raw) == expected, 'allocation_hash')
    value = parse(raw)
    need(value['schema'] == 'ironleaf-authlib-static-analysis-allocation-v1' and
         value['approved'] is True and value['classwide_opaque_approved'] is True and
         value['supervisor_sha256'] == source_hash and value['tool_sha256'] == TOOL and
         value['parent_sha256'] == PARENT and type(value['method_limit']) is int and
         value['method_limit'] == 3 and type(value['projection_limit']) is int and
         value['projection_limit'] == 16384 and type(value['expires_epoch']) is int and
         now+30 <= value['expires_epoch'] <= now+3600 and
         re.fullmatch('[0-9a-f]{32}', value['token']) and
         re.fullmatch('[0-9a-f]{64}', value['docker_sha256']), 'allocation_binding')
    return value
def terminal(report, projection, allocation_sha256, start, clock=time.monotonic, writer=store):
    report.update(pid=os.getpid(), allocation_sha256=allocation_sha256,
        elapsed_seconds=clock()-start, foreign_body_persisted=False,
        game_reference_invocations=0, no_retry=True, receipt_attempted=False)
    if clock() >= start+29:
        report.update(status='REFUSED', error='terminal_deadline')
    raw = encode(report)
    if len(raw) > 8192:
        report = {'status': 'REFUSED', 'error': 'receipt_cap', 'pid': os.getpid(),
                  'complete_report_bytes': len(raw), 'complete_report_sha256': digest(raw),
                  'allocation_sha256': allocation_sha256, 'receipt_attempted': False}
    try:
        need(clock() < start+29, 'receipt_deadline')
        report['receipt_attempted'] = True
        writer(JOB/'analysis.receipt.json', encode(report), 8192)
        need(clock() < start+30, 'receipt_deadline')
        report['receipt_persisted'] = True
    except BaseException as error:
        report.update(status='REFUSED', receipt_persisted=False,
                      receipt_error=type(error).__name__)
    return report, projection if report['status'] == 'PROJECTED' else b''

def analyze(allocation_bytes, allocation_sha256):
    start = time.monotonic()
    report, projection = {'status': 'REFUSED'}, b''
    try:
        value = allocation(allocation_bytes, allocation_sha256,
            digest(ordinary(Path(__file__).absolute(), 24576)), time.time())
        need(not JOB.exists() and ledger()+61440 <= PREP_CAP, 'exclusive_job_or_remaining_budget')
        JOB.mkdir(mode=0o700)
        ordinary(JDK/'bin/javap', 16328, TOOL, 16328)
        ordinary(Path(DOCKER), 134217728, value['docker_sha256'])
        verifier = Path('/workspace/reference-runtime-qualification/java-version-compatibility/jdk_tree.py')
        raw = ordinary(verifier, 4096, '63eb425b3dadf7cb8c11737c20d8b198d4b8a2595d24f2941bede09c71cef5b4')
        namespace = {'__name__': 'original_tree_verifier', '__file__': str(verifier)}
        exec(compile(raw, str(verifier), 'exec'), namespace)
        need(namespace['verified'](str(JDK), min(start+24, time.monotonic()+5))['sha256'] == TREE, 'JDK_tree')
        classes, identity = inputs()
        (JOB/'classes').mkdir(mode=0o700)
        for name, data in classes.items():
            store(JOB/'classes'/name, data, 32768)
        report, projection = supervise(Engine(start), value['token'])
        report['input'] = identity
    except BaseException as error:
        report.update(status='REFUSED', error=str(error) if isinstance(error, Refusal) else type(error).__name__)
    return terminal(report, projection, allocation_sha256, start)

if __name__ == '__main__':
    raise SystemExit('Separate reviewed allocation required.')
