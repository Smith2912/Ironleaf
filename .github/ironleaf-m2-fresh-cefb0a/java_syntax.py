"""Java 25 syntax planning and custody only; never starts a process.

The outer supervisor owns deadlines, process groups and log reader lifetimes.
These checks do not establish Windows JDK custody or game/reference execution.
"""
import hashlib
import os
from pathlib import Path
import re
import stat
import struct

SOURCE_SHA256 = '4781c2885c813c750c1bef8c1ed340980bf6e6d185f10194590fa39704a42ea6'
SOURCE_BYTES = 37631
LOG_LIMIT = 65536
CLASS_LIMIT = 1048576


def require(ok, message):
    if not ok:
        raise ValueError(message)


def ordinary(path, directory=False):
    path = Path(path)
    require(path.is_absolute(), 'absolute path required')
    for item in [path, *path.parents]:
        st = item.lstat()
        require(not stat.S_ISLNK(st.st_mode), 'symlink refused')
        require(not getattr(st, 'st_file_attributes', 0) & 0x400, 'reparse point refused')
    st = path.stat()
    require(stat.S_ISDIR(st.st_mode) if directory else stat.S_ISREG(st.st_mode), 'ordinary file/directory required')
    return st


def seal(path, maximum):
    path = Path(path)
    before = ordinary(path)
    require(before.st_size <= maximum and before.st_nlink == 1, 'size/link bound')
    digest = hashlib.sha256()
    total = 0
    descriptor = os.open(path, os.O_RDONLY | getattr(os, 'O_NOFOLLOW', 0) | getattr(os, 'O_NONBLOCK', 0) | getattr(os, 'O_BINARY', 0))
    with os.fdopen(descriptor, 'rb') as handle:
        opened = os.fstat(handle.fileno())
        require(stat.S_ISREG(opened.st_mode) and opened.st_nlink == 1 and (opened.st_dev, opened.st_ino) == (before.st_dev, before.st_ino), 'open identity changed')
        while True:
            data = handle.read(min(1048576, maximum - total + 1))
            if not data:
                break
            total += len(data)
            require(total <= maximum, 'stream bound')
            digest.update(data)
        after = os.fstat(handle.fileno())
    current = ordinary(path)
    signature = lambda s: (s.st_dev, s.st_ino, s.st_size, s.st_mtime_ns)
    # Windows stat/fstat expose different historical ctime semantics. Compare
    # path ctime to path ctime; descriptor identity/size/mtime still must agree.
    require(signature(before) == signature(opened) == signature(after) == signature(current)
            and before.st_ctime_ns == current.st_ctime_ns and total == before.st_size, 'file changed while sealing')
    return {'path': str(path), 'bytes': total, 'sha256': digest.hexdigest(),
            'device': before.st_dev, 'inode': before.st_ino,
            'mtime_ns': before.st_mtime_ns, 'ctime_ns': before.st_ctime_ns}


def _read_sealed(identity, maximum):
    path = Path(identity['path'])
    require(seal(path, maximum) == identity, 'read seal changed')
    descriptor = os.open(path, os.O_RDONLY | getattr(os, 'O_NOFOLLOW', 0) | getattr(os, 'O_NONBLOCK', 0) | getattr(os, 'O_BINARY', 0))
    with os.fdopen(descriptor, 'rb') as handle:
        st = os.fstat(handle.fileno())
        require(stat.S_ISREG(st.st_mode) and (st.st_dev, st.st_ino) == (identity['device'], identity['inode']), 'read identity changed')
        data = handle.read(maximum + 1)
    require(len(data) == identity['bytes'] and hashlib.sha256(data).hexdigest() == identity['sha256'], 'read bytes changed')
    require(seal(path, maximum) == identity, 'read post-seal changed')
    return data


def _jdk(home):
    ordinary(home, True)
    paths = {'release': (home / 'release', 65536),
             'javac': (home / 'bin' / 'javac', 16 * 1048576),
             'modules': (home / 'lib' / 'modules', 512 * 1048576)}
    identities = {name: seal(path, maximum) for name, (path, maximum) in paths.items()}
    release = _read_sealed(identities['release'], 65536).decode('utf-8')
    versions = re.findall(r'^JAVA_VERSION="([^"\r\n]+)"$', release, re.M)
    require(len(versions) == 1 and re.fullmatch(r'25(?:\.[0-9]+)*(?:\+[0-9A-Za-z.-]+)?', versions[0]), 'JDK release must be stable Java 25')
    require(seal(home / 'release', 65536) == identities['release'], 'release changed')
    require(os.access(home / 'bin' / 'javac', os.X_OK), 'javac not executable')
    return identities, versions[0]


def prepare(environment, base):
    """Refuse before process creation; return explicit argv/env and raw seals."""
    require(environment.get('JAVA_HOME_25_X64'), 'preinstalled JAVA_HOME_25_X64 required')
    home = Path(environment['JAVA_HOME_25_X64'])
    identities, release_version = _jdk(home)
    source = Path(__file__).absolute().parent / 'FiniteStaticObserver.java'
    source_identity = seal(source, SOURCE_BYTES)
    require(source_identity['bytes'] == SOURCE_BYTES and source_identity['sha256'] == SOURCE_SHA256, 'original source pin mismatch')
    base = Path(base)
    ordinary(base, True)
    root = base / 'java-syntax'
    require(not root.exists() and not root.is_symlink(), 'fresh owned root required')
    root.mkdir(mode=0o700)
    os.chmod(root, 0o700)
    for name in ('empty', 'classes'):
        (root / name).mkdir(mode=0o700)
        os.chmod(root / name, 0o700)
    clean = {key: value for key, value in environment.items()
             if not key.upper().startswith(('JAVA', 'JDK', '_JAVA', 'JRE', 'CLASSPATH', 'PYTHON', 'LD_', 'DYLD_', 'BASH_', 'ENV'))
             and key.upper() not in ('SHELLOPTS', 'CDPATH', 'GCONV_PATH', 'GLIBC_TUNABLES')}
    clean['JAVA_HOME'] = str(home)
    clean['LC_ALL'] = 'C'
    javac = str(home / 'bin' / 'javac')
    prefix = [javac, '-J-Xms16m', '-J-Xmx128m']
    return {'base': str(base), 'root': str(root), 'empty': str(root / 'empty'),
            'classes': str(root / 'classes'), 'source': str(source), 'home': str(home),
            'env': clean, 'source_identity': source_identity, 'jdk': identities,
            'release_version': release_version,
            'directories': {name: (ordinary(root / name, True).st_dev, ordinary(root / name, True).st_ino) for name in ('empty', 'classes')},
            'root_identity': (ordinary(root, True).st_dev, ordinary(root, True).st_ino),
            'version_argv': prefix + ['--version'],
            'compile_argv': prefix + ['-proc:none', '--release', '25', '-classpath', str(root / 'empty'), '-sourcepath', str(root / 'empty'), '-d', str(root / 'classes'), str(source)]}


def observe_process(pid, plan):
    """Bind /proc/PID/exe (kernel symlink) to the preflight ordinary javac."""
    require(type(pid) is int and pid > 0, 'positive process ID required')
    expected = plan['jdk']['javac']
    require(seal(expected['path'], 16 * 1048576) == expected, 'javac preflight seal changed')
    link = Path('/proc') / str(pid) / 'exe'
    target = os.readlink(link)
    st = link.stat()
    require(target == expected['path'] and (st.st_dev, st.st_ino) == (expected['device'], expected['inode']), 'observed executable differs from sealed javac')
    return {'pid': pid, 'exe': target, 'device': st.st_dev, 'inode': st.st_ino, 'sha256': expected['sha256']}


def closed_logs(base, label, record):
    """Verify supervisor closure plus both retained, hash-bound raw streams.

    Accept only the reviewed outer supervisor's stop/reader/output schema.
    Shared 60-second / combined two-phase 64KiB bounds remain supervisor-owned.
    """
    require(label in ('jdk25-version', 'jdk25-helper-compile') and record.get('label') == label, 'unknown Java phase')
    require(type(record.get('exit')) is int and record['exit'] == 0, 'javac nonzero exit')
    require(all(key in record and record[key] is None for key in ('primary_failure', 'stop_failure', 'log_finalization_failure')), 'supervisor failure')
    require(all(record.get(key) is True for key in ('stop_confirmed', 'readers_closed', 'outputs_closed')) and record.get('reader_eof') == {'stdout': True, 'stderr': True}, 'process/output closure missing')
    require(not record.get('timed_out', False), 'timeout')
    base = Path(base)
    ordinary(base, True)
    output = {}
    total = 0
    for stream in ('stdout', 'stderr'):
        bound = record['logs'][stream]
        path = base / 'evidence' / (label + '.' + stream + '.log')
        got = seal(path, LOG_LIMIT)
        require(type(bound['bytes']) is int and got['bytes'] == bound['bytes'] and got['sha256'] == bound['sha256'], 'raw log identity mismatch')
        total += got['bytes']
        data = _read_sealed(got, LOG_LIMIT)
        output[stream] = data
    require(total <= LOG_LIMIT, 'combined log bound')
    return output


def accept_version(stdout, stderr):
    require(isinstance(stdout, bytes) and isinstance(stderr, bytes), 'raw version bytes required')
    require(stderr == b'' and re.fullmatch(rb'javac 25(?:\.[0-9]+)*(?:\+[0-9A-Za-z.-]+)?\r?\n?', stdout), 'exact javac 25 version required')
    return stdout.decode('ascii').strip()


def _class_name(data):
    require(len(data) >= 10 and data[:4] == b'\xca\xfe\xba\xbe', 'class magic')
    require(struct.unpack_from('>H', data, 6)[0] == 69, 'Java 25 class version required')
    count = struct.unpack_from('>H', data, 8)[0]
    pool, offset, index = {}, 10, 1
    def take(n):
        nonlocal offset
        require(offset + n <= len(data), 'truncated class')
        result = data[offset:offset+n]
        offset += n
        return result
    while index < count:
        tag = take(1)[0]
        if tag == 1:
            length = int.from_bytes(take(2), 'big')
            pool[index] = (tag, take(length))
        elif tag == 7:
            pool[index] = (tag, int.from_bytes(take(2), 'big'))
        elif tag in (3, 4, 9, 10, 11, 12, 17, 18):
            take(4)
        elif tag in (5, 6):
            take(8)
            index += 1
        elif tag in (8, 16, 19, 20):
            take(2)
        elif tag == 15:
            take(3)
        else:
            raise ValueError('unknown constant pool tag')
        index += 1
    take(2)
    this = int.from_bytes(take(2), 'big')
    require(this in pool and pool[this][0] == 7, 'class identity missing')
    utf = pool[this][1]
    require(utf in pool and pool[utf][0] == 1, 'class name missing')
    return pool[utf][1].decode('ascii')


def _owned(plan):
    root = Path(plan['root'])
    require(root == Path(plan['base']) / 'java-syntax', 'owned root containment')
    st = ordinary(root, True)
    require((st.st_dev, st.st_ino) == tuple(plan['root_identity']), 'owned root replaced')
    require({p.name for p in root.iterdir()} == {'empty', 'classes'}, 'unexpected owned root files')
    for name in ('empty', 'classes'):
        st = ordinary(root / name, True)
        require((st.st_dev, st.st_ino) == tuple(plan['directories'][name]), 'owned directory replaced')
    require(not list((root / 'empty').iterdir()), 'empty classpath contaminated')
    return root


def _classes(plan, require_one):
    root = _owned(plan)
    files = sorted((root / 'classes').iterdir())
    require((1 if require_one else 0) <= len(files) <= 8, 'class count bound')
    result, total = [], 0
    for path in files:
        require(re.fullmatch(r'FiniteStaticObserver(?:\$[A-Za-z0-9_$]+)?\.class', path.name), 'unexpected generated file')
        item = seal(path, CLASS_LIMIT)
        total += item['bytes']
        require(total <= CLASS_LIMIT, 'class total bound')
        data = _read_sealed(item, CLASS_LIMIT)
        require(_class_name(data) == path.stem, 'class filename/name mismatch')
        result.append({'name': path.name, **item})
    if require_one:
        require(any(item['name'] == 'FiniteStaticObserver.class' for item in result), 'top-level class missing')
    return result


def cleanup(plan):
    """Delete only prevalidated owned output; unknown files stop all deletion."""
    classes = _classes(plan, False)
    for item in classes:
        require(seal(item['path'], CLASS_LIMIT) == {k: v for k, v in item.items() if k != 'name'}, 'class changed before cleanup')
    root = _owned(plan)
    for item in classes:
        Path(item['path']).unlink()
    require(not list((root / 'classes').iterdir()), 'class leftovers')
    (root / 'classes').rmdir()
    (root / 'empty').rmdir()
    root.rmdir()
    require(not root.exists(), 'owned cleanup leftovers')
    return {'removed_classes': len(classes), 'leftovers': False}


def finish(plan):
    source = seal(plan['source'], SOURCE_BYTES)
    require(source == plan['source_identity'], 'original helper changed')
    jdk, version = _jdk(Path(plan['home']))
    require(jdk == plan['jdk'] and version == plan['release_version'], 'JDK changed')
    classes = _classes(plan, True)
    receipt = {'scope': 'Java 25 syntax/API only; no helper execution or game initialization',
               'source': source, 'jdk': jdk, 'release_version': version, 'classes': classes}
    receipt['cleanup'] = cleanup(plan)
    return receipt
