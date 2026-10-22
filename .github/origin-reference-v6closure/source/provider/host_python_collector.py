"""SOURCE ONLY: guarded read-only host provider producer. Never run before ROOT review.
No signal handler installation, execution, writes, fallback, network or JDK path.
Caller owns one absolute hardwatchdog; injected ELF parser is separately pinned.
"""
import hashlib
import json
import os
import re
import stat
import time
import profile_contract as contract

MAX_ENTRIES=2048
MAX_DEPTH=16
MAX_READ=536870912
MAX_REPORT=1048576
REPORT_ENVELOPE_RESERVE=65536
WORK_SECONDS=58
TOTAL_SECONDS=60
CHUNK=1048576
SAFE_PATH=re.compile(r"/[A-Za-z0-9_./+\-]{1,511}\Z")

class StopCollection(contract.ProfileError):pass

def path_allowed(path,policy):
    if not isinstance(path,str) or not SAFE_PATH.fullmatch(path):return False
    if any(p in ('','.','..') for p in path.split('/')[1:]) or path.endswith('/'):return False
    if policy=='docker':return path==contract.DOCKER
    if policy=='python':return path==contract.PYTHON
    if policy=='stdlib':return path==contract.STDLIB or path.startswith(contract.STDLIB+'/')
    if policy=='oslib':return path.startswith(contract.LIBROOT+'/') and '/' not in path[len(contract.LIBROOT)+1:]
    return False

def identity(info):
    return (info.st_dev, info.st_ino, info.st_mode, info.st_uid, info.st_gid,
            info.st_nlink, info.st_size, info.st_mtime_ns, info.st_ctime_ns)


def metadata(info):
    return {"device": info.st_dev, "inode": info.st_ino,
            "mode": format(stat.S_IMODE(info.st_mode), "04o"),
            "uid": info.st_uid, "gid": info.st_gid, "links": info.st_nlink,
            "bytes": info.st_size, "mtime_ns": info.st_mtime_ns,
            "ctime_ns": info.st_ctime_ns}


class _GuardedCollector:
    def __init__(self):
        self.started = time.monotonic()
        self.deadline = self.started + WORK_SECONDS
        self.entries = 0
        self.read_bytes = 0
        self.row_bytes = 0
        self.rows = []
        self.seen_paths = set()
        self.seen_files = {}
        self.owners = frozenset((0, os.geteuid()))
        self.jdk_release = {}
        self.packages = []
        self.os_release = {}
        self.jdk_records = []


    def check(self):
        if time.monotonic() >= self.deadline:
            raise StopCollection("monotonic_work_deadline")


    def add(self, row):
        self.check()
        encoded = json.dumps(row, ensure_ascii=True, sort_keys=True,
                             separators=(",", ":")).encode("ascii")
        # Actual envelope serialization is checked later, with an explicit failure fallback.
        if self.row_bytes + len(encoded) + 1 > MAX_REPORT - REPORT_ENVELOPE_RESERVE:
            raise StopCollection("report_row_budget")
        self.row_bytes += len(encoded) + 1
        self.rows.append(row)


    def entry(self):
        self.check()
        if self.entries >= MAX_ENTRIES:
            raise StopCollection("entry_budget")
        self.entries += 1


    def safe_owner_mode(self, info, is_link=False):
        return (info.st_uid in self.owners
                and (is_link or stat.S_IMODE(info.st_mode) & 0o022 == 0))


    def canonical(self, original, policy):
        """Compute a bounded realpath with explicit symlink/ancestor observations.

        A symlink may redirect only to another allowlisted final path. Never walk
        a link to a new root, and never use shell/PATH discovery. This is not a lock.
        """
        if not path_allowed(original, policy):
            raise StopCollection("path_outside_fixed_policy")
        path = original
        if "/" not in self.seen_paths:
            self.entry()
            self.seen_paths.add("/")
        root_info = os.lstat("/")
        root_ok = stat.S_ISDIR(root_info.st_mode) and self.safe_owner_mode(root_info)
        observations = [{"path": "/", **metadata(root_info),
                         "owner_mode_collection_policy_ok": root_ok}]
        if not root_ok:
            self.add({"kind": "path_resolution_refused", "requested": original,
                      "observations": observations})
            raise StopCollection("root_ancestor_directory_owner_or_mode")
        for _ in range(MAX_DEPTH):
            self.check()
            parts = path.split("/")[1:]
            if len(parts) > MAX_DEPTH:
                raise StopCollection("absolute_path_depth")
            prefix = ""
            restarted = False
            for index, part in enumerate(parts):
                self.check()
                prefix += "/" + part
                if prefix not in self.seen_paths:
                    self.entry()
                    self.seen_paths.add(prefix)
                before = os.lstat(prefix)
                link = stat.S_ISLNK(before.st_mode)
                observed = {"path": prefix, **metadata(before),
                            "owner_mode_collection_policy_ok": self.safe_owner_mode(before, link)}
                if not self.safe_owner_mode(before, link):
                    observations.append(observed)
                    self.add({"kind": "path_resolution_refused", "requested": original,
                              "observations": observations})
                    raise StopCollection("ancestor_owner_or_mode")
                if link:
                    target = os.readlink(prefix)
                    if len(target) > 512 or not target.isascii():
                        raise StopCollection("symlink_target_metadata_bound")
                    observed["symlink_target"] = target
                    observations.append(observed)
                    if identity(before) != identity(os.lstat(prefix)):
                        raise StopCollection("symlink_changed")
                    candidate = os.path.normpath(os.path.join(
                        target if target.startswith("/") else os.path.join(os.path.dirname(prefix), target),
                        *parts[index + 1:]))
                    if not path_allowed(candidate, policy):
                        self.add({"kind": "path_resolution_refused", "requested": original,
                                  "observations": observations})
                        raise StopCollection("symlink_destination_outside_policy")
                    path = candidate
                    restarted = True
                    break
                if index < len(parts) - 1 and not stat.S_ISDIR(before.st_mode):
                    raise StopCollection("non_directory_ancestor")
                observations.append(observed)
            if not restarted:
                self.add({"kind": "bounded_realpath", "requested": original,
                          "canonical": path, "observations": observations})
                return path
        raise StopCollection("symlink_hop_budget")


    def open_canonical(self, path, directory=False):
        """Open from a held root descriptor, refusing every ancestor symlink."""
        self.check()
        parts = path.split("/")[1:]
        if not 1 <= len(parts) <= MAX_DEPTH:
            raise StopCollection("canonical_open_depth")
        dir_flags = os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW | os.O_CLOEXEC
        current = os.open("/", dir_flags)
        try:
            root_info = os.fstat(current)
            if not stat.S_ISDIR(root_info.st_mode) or not self.safe_owner_mode(root_info):
                raise StopCollection("opened_root_directory_owner_or_mode")
            for part in parts[:-1]:
                self.check()
                next_fd = os.open(part, dir_flags, dir_fd=current)
                os.close(current)
                current = next_fd
                if not self.safe_owner_mode(os.fstat(current)):
                    raise StopCollection("opened_ancestor_owner_or_mode")
            flags = dir_flags if directory else os.O_RDONLY | os.O_NOFOLLOW | os.O_CLOEXEC | os.O_NONBLOCK
            result = os.open(parts[-1], flags, dir_fd=current)
            return result
        finally:
            os.close(current)


class HostPythonCollector(_GuardedCollector):
    """One instance across Python and JRE-external augmentation; never stages."""
    def __init__(self,elf_parser,*,started_monotonic,relocatable_parser):
        now=time.monotonic()
        if type(started_monotonic) not in (int,float) or not 0<=started_monotonic<=now:
            raise StopCollection('invalid_absolute_start')
        if not callable(elf_parser) or not callable(relocatable_parser) or not hasattr(os,'pread'):
            raise StopCollection('parser_or_POSIX_pread_required')
        super().__init__()
        self.started=started_monotonic
        self.deadline=min(self.deadline,self.started+WORK_SECONDS)
        self.hard_deadline=self.started+TOTAL_SECONDS
        self._parser=elf_parser
        self._data_parser=relocatable_parser
        self._data_certificates={}
        self._files={};self._file_keys={};self._policies={};self._parsed={}
        self._providers={};self._directories={};self._stdlib_links=[]
        self._declared_alias_bindings=[];self._auxiliary_certificate=None
        self._spec=None;self._python_done=False
        self._failed=False;self._docker_tool=None;self._mount_before=None;self._stdlib_ancestors=[]
        self._diagnostic_failure_context=None
        self.check()

    def check(self):
        if getattr(self,'_failed',False):raise StopCollection('collector_terminal_failure')
        super().check()

    def _call(self,operation,*args):
        try:
            self.check();return operation(*args)
        except BaseException:
            self._failed=True
            raise

    def inspect_python(self,spec):return self._call(self._inspect_python,spec)

    def augment_native(self,spec):return self._call(self._augment_native,spec)

    def snapshot(self):return self._call(self._snapshot)

    def inspect_docker_tool(self):return self._call(self._inspect_docker_tool)

    def _inspect_docker_tool(self):
        self.check()
        if self._docker_tool is not None:raise StopCollection('Docker_tool_already_inspected')
        path=self.canonical(contract.DOCKER,'docker')
        if path!=contract.DOCKER:raise StopCollection('Docker_canonical_retargeted')
        info=os.lstat(path)
        if not stat.S_ISREG(info.st_mode) or info.st_nlink!=1 or info.st_uid!=0 or not self.safe_owner_mode(info) or info.st_mode&0o111==0:
            raise StopCollection('Docker_root_ordinary_executable_policy')
        if not 0<info.st_size<=contract.MAX_DOCKER or info.st_size>MAX_READ-self.read_bytes:raise StopCollection('Docker_size_or_read_budget')
        fd=self.open_canonical(path);digest=hashlib.sha256();copied=0
        try:
            opened=os.fstat(fd)
            if identity(opened)!=identity(info):raise StopCollection('Docker_open_identity')
            while copied<info.st_size:
                self.check();request=min(CHUNK,info.st_size-copied,MAX_READ-self.read_bytes)
                if request<=0:raise StopCollection('aggregate_read_budget')
                block=os.read(fd,request);self.read_bytes+=len(block)
                if not block:raise StopCollection('Docker_short_read')
                digest.update(block);copied+=len(block)
            after_fd=os.fstat(fd);after_name=os.lstat(path)
            if identity(after_fd)!=identity(info) or identity(after_name)!=identity(info):raise StopCollection('Docker_bookend_change')
        finally:os.close(fd)
        self._docker_tool=dict(source=path,bytes=copied,sha256=digest.hexdigest(),ancestor_checks_pass=True,
          identity=list(identity(info)),
          identity_before=list(identity(info)),identity_opened=list(identity(opened)),
          identity_fd_after=list(identity(after_fd)),identity_name_after=list(identity(after_name)))
        self.add(dict(kind='Docker_tool_hash',source=path,bytes=copied,sha256=self._docker_tool['sha256']))
        return json.loads(json.dumps(self._docker_tool))

    def _read_mountinfo(self):
        """Exact SELF proc metadata stream only; provider size rules unchanged."""
        self.check();pid=os.getpid();path='/proc/'+str(pid)+'/mountinfo'
        for observed in ('/proc','/proc/'+str(pid),path):
            if observed not in self.seen_paths:self.entry();self.seen_paths.add(observed)
        info=os.lstat(path)
        if not stat.S_ISREG(info.st_mode) or info.st_nlink!=1 or not self.safe_owner_mode(info):raise StopCollection('mountinfo_owner_type')
        fd=self.open_canonical(path);raw=bytearray()
        try:
            opened=os.fstat(fd)
            if identity(opened)!=identity(info):raise StopCollection('mountinfo_open_identity')
            while True:
                self.check();request=min(4096,contract.MAX_MOUNTINFO+1-len(raw),MAX_READ-self.read_bytes)
                if request<=0:raise StopCollection('mountinfo_or_read_budget')
                block=os.read(fd,request);self.read_bytes+=len(block)
                if len(raw)+len(block)>contract.MAX_MOUNTINFO:raise StopCollection('mountinfo_64KiB')
                if not block:break
                raw.extend(block)
            after_fd=os.fstat(fd);after_name=os.lstat(path)
            if identity(after_fd)!=identity(info) or identity(after_name)!=identity(info):raise StopCollection('mountinfo_bookend_change')
        finally:os.close(fd)
        if not raw or not raw.endswith(b'\n'):raise StopCollection('mountinfo_incomplete')
        def unescape(value):
            def replace(match):
                code=match.group(1)
                if code not in ('040','011','012','134'):raise StopCollection('mountinfo_escape')
                return chr(int(code,8))
            decoded=re.sub(r'\\([0-9]{3})',replace,value)
            if '\\' in decoded or '\x00' in decoded:raise StopCollection('mountinfo_path_encoding')
            return decoded
        relevant=[];seen=set();lines=raw.decode('utf-8','strict').splitlines()
        if len(lines)>MAX_ENTRIES:raise StopCollection('mountinfo_record_cap')
        for line in lines:
            self.check();parts=line.split(' ')
            if parts.count('-')!=1:raise StopCollection('mountinfo_separator')
            split=parts.index('-')
            if split<6 or len(parts)!=split+4:raise StopCollection('mountinfo_fields')
            if not parts[0].isdigit() or not parts[1].isdigit() or not re.fullmatch(r'[0-9]+:[0-9]+',parts[2]):raise StopCollection('mountinfo_numbers')
            key=int(parts[0])
            if key in seen:raise StopCollection('mountinfo_duplicate_id')
            seen.add(key);mountpoint=unescape(parts[4])
            if not mountpoint.startswith('/'):raise StopCollection('mountinfo_mountpoint')
            if mountpoint.startswith(contract.STDLIB+'/'):raise StopCollection('stdlib_nested_mount')
            if mountpoint=='/' or mountpoint==contract.STDLIB or contract.STDLIB.startswith(mountpoint.rstrip('/')+'/'):
                relevant.append(dict(mount_id=key,parent_id=int(parts[1]),device=parts[2],root=unescape(parts[3]),mountpoint=mountpoint,
                  options=parts[5],optional=parts[6:split],fstype=parts[split+1],source=unescape(parts[split+2]),super_options=parts[split+3]))
        if not any(row['mountpoint']=='/' for row in relevant):raise StopCollection('mountinfo_root_missing')
        relevant.sort(key=lambda row:row['mount_id'])
        return dict(logical_source='/proc/self/mountinfo',bytes=len(raw),sha256=hashlib.sha256(raw).hexdigest(),
          relevant_mounts=relevant,relevant_sha256=hashlib.sha256(contract._json(relevant)).hexdigest(),no_nested_mounts=True,
          identity_before=list(identity(info)),identity_opened=list(identity(opened)),identity_fd_after=list(identity(after_fd)),identity_name_after=list(identity(after_name)))

    def _spec_check(self,spec):
        if not isinstance(spec,dict):raise StopCollection('spec_type')
        context=spec.get('native_seed_context')
        if context is not None and not isinstance(context,dict):raise StopCollection('native_context')
        expected=contract.make_spec(spec.get('controller_sha256'),spec.get('required_imports'),
          native_seed_sonames=spec.get('native_seed_sonames',()),
          jre_archive_sha256=None if context is None else context.get('jre_archive_sha256'),
          jre_elf_manifest_sha256=None if context is None else context.get('jre_elf_manifest_sha256'))
        if not contract._same_data_policy(spec.get('nonloader_data_policy'),expected['nonloader_data_policy']):
            raise StopCollection('spec_nonloader_data_policy_types_binding')
        if not contract._same_data_policy(spec.get('amd64_plt_policy'),expected['amd64_plt_policy']):
            raise StopCollection('spec_AMD64_PLT_policy_types_binding')
        if not contract._same_data_policy(spec.get('declared_alias_dependency_policy'),expected['declared_alias_dependency_policy']):
            raise StopCollection('spec_declared_alias_dependency_policy_types_binding')
        if spec!=expected:raise StopCollection('spec_changed')

    def _window(self,fd,size,offset,length):
        self.check()
        if type(offset) is not int or type(length) is not int or not 0<=length<=CHUNK or not 0<=offset<=size or offset+length>size:
            raise StopCollection('ELF_window_bounds')
        if length>MAX_READ-self.read_bytes:raise StopCollection('aggregate_read_budget')
        data=os.pread(fd,length,offset);self.read_bytes+=len(data)
        if len(data)!=length:raise StopCollection('short_ELF_window')
        return data

    def _elf_metadata(self,value,file_bytes):
        self.check()
        if not isinstance(value,dict):raise StopCollection('ELF_parser_result')
        fields=('elf_class','machine','byte_order','elf_type','interp','soname','needed','rpath','runpath','unsupported_dynamic_tags','amd64_plt')
        if any(k not in value for k in fields):raise StopCollection('ELF_parser_fields')
        record={k:value[k] for k in fields}
        contract._validate_amd64_plt_metadata(record['amd64_plt'],file_bytes)
        if not (record['elf_class']==64 and record['machine']==62 and record['byte_order']=='little' and record['elf_type'] in (2,3)):
            raise StopCollection('unsupported_ELF_ABI')
        if record['interp'] not in (None,contract.INTERP):raise StopCollection('unsupported_interpreter')
        if record['rpath']!=[] or record['runpath']!=[] or record['unsupported_dynamic_tags']!=[]:
            raise StopCollection('dynamic_search_or_extra_edges')
        record['rpath']=None;record['runpath']=None
        if record['soname'] is not None and not contract._soname(record['soname']):raise StopCollection('ELF_SONAME')
        needed=record['needed']
        if not isinstance(needed,list) or len(needed)>64 or not all(contract._soname(n) for n in needed) or len(set(needed))!=len(needed):
            raise StopCollection('ELF_NEEDED_names')
        return record

    def _parse_elf_diagnostic(self,fd,info,opened,path,kind,policy,directory_fd,name,relocatable_data=False):
        """Capture only the parser's existing charged64-byte header window.
        A refusal still propagates unchanged. No additional read or path search.
        Failure metadata never authorizes the file or completes its body hash.
        """
        header=None
        before=dict(entries=self.entries,body_read_bytes=self.read_bytes,
                    elapsed_seconds=time.monotonic()-self.started)
        parent_before=None if directory_fd is None else list(identity(os.fstat(directory_fd)))
        def reader(offset,length):
            nonlocal header
            data=self._window(fd,info.st_size,offset,length)
            if offset==0 and length==64:header=bytes(data)
            return data
        try:
            if relocatable_data:return self._data_parser(reader,info.st_size)
            return self._elf_metadata(self._parser(reader,info.st_size),info.st_size)
        except Exception as failure:
            context=dict(schema='ironleaf-failed-provider-ELF-context-v1',
              canonical_source_at_open=path,kind_requested=kind,policy=policy,
              parser_exception=type(failure).__name__,parser_reason=str(failure)[:256],
              source_file_bytes=info.st_size,whole_file_hash_complete=False,
              header_source='Existingparserread_at(0,64) window; alreadycharged; no diagnosticreread',
              header_bytes=0 if header is None else len(header),
              header_hex=None if header is None else header.hex(),
              header_prefix_sha256=None if header is None else hashlib.sha256(header).hexdigest(),
              identity_before=list(identity(info)),identity_opened=list(identity(opened)),
              identity_fd_after=None,identity_name_after=None,parent_identity_before=parent_before,
              parent_identity_after=None,file_bookends_equal=False,parent_bookends_equal=directory_fd is None,
              header_bound_to_current_name=False,ledger_before=before,
              metadata_bookend_errors=[],runtime_admitted=False,provenance_attested=False,
              reference_attempt_started=False)
            self._diagnostic_failure_context=context
            if header is not None:
                context['elf_class_byte']=header[4];context['data_encoding_byte']=header[5]
                order={1:'little',2:'big'}.get(header[5])
                if order is not None and header[4] in (1,2):
                    offset=48 if header[4]==2 else 36
                    context.update(header_declared_byte_order=order,
                      e_type=int.from_bytes(header[16:18],order),
                      e_machine=int.from_bytes(header[18:20],order),
                      e_flags=int.from_bytes(header[offset:offset+4],order))
            # Respect the original soft/hard clock even on the failure path.
            if time.monotonic()<self.deadline:
                for key,observe in (
                    ('identity_fd_after',lambda:list(identity(os.fstat(fd)))),
                    ('identity_name_after',lambda:list(identity(os.lstat(path) if directory_fd is None
                       else os.stat(name,dir_fd=directory_fd,follow_symlinks=False))))):
                    if time.monotonic()>=self.deadline:break
                    try:context[key]=observe()
                    except OSError as error:context['metadata_bookend_errors'].append(dict(field=key,errno=error.errno))
                if directory_fd is not None and time.monotonic()<self.deadline:
                    try:context['parent_identity_after']=list(identity(os.fstat(directory_fd)))
                    except OSError as error:context['metadata_bookend_errors'].append(dict(field='parent_identity_after',errno=error.errno))
                context['file_bookends_equal']=all(context[k]==context['identity_before'] for k in
                    ('identity_opened','identity_fd_after','identity_name_after'))
                context['parent_bookends_equal']=(directory_fd is None or
                    context['parent_identity_before']==context['parent_identity_after'])
                context['header_bound_to_current_name']=(header is not None and
                    context['file_bookends_equal'] and context['parent_bookends_equal'])
            context['ledger_after']=dict(entries=self.entries,body_read_bytes=self.read_bytes,
                                        elapsed_seconds=time.monotonic()-self.started)
            context['same_absolute_soft_deadline']=self.deadline
            context['same_absolute_hard_deadline']=self.hard_deadline
            raise

    def _file(self,path,info,kind,policy,directory_fd=None,name=None):
        self.check()
        if not stat.S_ISREG(info.st_mode) or info.st_nlink!=1:raise StopCollection('ordinary_single_link_file_required')
        if not self.safe_owner_mode(info):raise StopCollection('file_owner_or_mode')
        auxiliary_candidate=path==contract.AUXILIARY_SOURCE
        if (kind==contract.AUXILIARY_KIND or policy=='fixed_python_source') and not auxiliary_candidate:
            raise StopCollection('auxiliary_source_only_fixed_literal')
        if auxiliary_candidate and not (policy=='fixed_python_source' and kind==contract.AUXILIARY_KIND
                and directory_fd is not None and info.st_uid==0 and 0<=info.st_size<=contract.MAX_AUXILIARY_SOURCE):
            raise StopCollection('auxiliary_source_literal_role_owner_size')
        data_candidate=path==contract.RELOCATABLE_DATA
        if data_candidate and not (policy=='stdlib' and kind=='stdlib_file' and directory_fd is not None
                and info.st_uid==0 and info.st_mode&0o111==0):
            raise StopCollection('relocatable_data_literal_source_owner_nonexec_policy')
        data_parent_before=None
        if data_candidate:
            parent=os.fstat(directory_fd)
            if not stat.S_ISDIR(parent.st_mode) or parent.st_uid!=0 or not self.safe_owner_mode(parent):
                raise StopCollection('relocatable_data_parent_policy')
            data_parent_before=list(identity(parent))
        if info.st_size<0 or info.st_size>MAX_READ-self.read_bytes:raise StopCollection('aggregate_read_budget')
        key=(info.st_dev,info.st_ino)
        if key in self._file_keys:
            oldpath=self._file_keys[key]
            if oldpath!=path or self._files[path]['identity_before']!=list(identity(info)):
                raise StopCollection('duplicate_file_identity_changed')
            return self._files[path]
        flags=os.O_RDONLY|os.O_NOFOLLOW|os.O_CLOEXEC|os.O_NONBLOCK
        fd=self.open_canonical(path) if directory_fd is None else os.open(name,flags,dir_fd=directory_fd)
        digest=hashlib.sha256();copied=0;parsed=None
        try:
            opened=os.fstat(fd)
            if identity(opened)!=identity(info):raise StopCollection('file_open_identity_changed')
            magic=self._window(fd,info.st_size,0,min(4,info.st_size))
            if magic==b'\x7fELF':
                if auxiliary_candidate:raise StopCollection('auxiliary_python_source_ELF_refused')
                if len(self._parsed)+len(self._data_certificates)>=contract.MAX_ELF_OBJECTS:raise StopCollection('ELF_object_budget')
                parsed=self._parse_elf_diagnostic(fd,info,opened,path,kind,policy,directory_fd,name,data_candidate)
                if data_candidate:kind=contract.DATA_KIND
                elif kind=='stdlib_file':kind='stdlib_elf'
            elif data_candidate:raise StopCollection('relocatable_data_ELF_magic_required')
            elif kind not in ('stdlib_file',contract.AUXILIARY_KIND):raise StopCollection('ELF_required')
            if identity(os.fstat(fd))!=identity(info):raise StopCollection('ELF_parse_bookend_changed')
            if info.st_size>MAX_READ-self.read_bytes:raise StopCollection('aggregate_read_budget')
            while copied<info.st_size:
                self.check();request=min(CHUNK,info.st_size-copied,MAX_READ-self.read_bytes)
                if request<=0:raise StopCollection('aggregate_read_budget')
                chunk=os.read(fd,request);self.read_bytes+=len(chunk)
                if not chunk:raise StopCollection('short_file')
                copied+=len(chunk);digest.update(chunk)
            final_name=os.lstat(path) if directory_fd is None else os.stat(name,dir_fd=directory_fd,follow_symlinks=False)
            final_fd=os.fstat(fd)
            if identity(final_fd)!=identity(info) or identity(final_name)!=identity(info):raise StopCollection('file_bookend_changed')
            data_parent_after=None if not data_candidate else list(identity(os.fstat(directory_fd)))
            if data_candidate and data_parent_after!=data_parent_before:
                raise StopCollection('relocatable_data_parent_bookend_changed')
        finally:os.close(fd)
        row=dict(source=path,kind=kind,bytes=copied,sha256=digest.hexdigest(),destinations=[path],
          identity_before=list(identity(info)),identity_opened=list(identity(opened)),
          identity_fd_after=list(identity(final_fd)),identity_name_after=list(identity(final_name)))
        self._files[path]=row;self._file_keys[key]=path;self._policies[path]=policy
        if data_candidate:
            self._data_certificates[path]=dict(schema='ironleaf-nonloader-stdlib-data-certificate-v1',
                source=path,kind=contract.DATA_KIND,role='nonloader_relocatable_data',
                bytes=copied,sha256=row['sha256'],layout=parsed,whole_file_hash_complete=True,
                identity_before=row['identity_before'],identity_opened=row['identity_opened'],
                identity_fd_after=row['identity_fd_after'],identity_name_after=row['identity_name_after'],
                parent_source=path.rsplit('/',1)[0],parent_identity_before=data_parent_before,
                parent_identity_after=data_parent_after,runtime_dependency_seed=False)
        elif parsed is not None:self._parsed[path]=parsed
        self.add(dict(kind='provider_file_hash',source=path,bytes=copied,sha256=row['sha256']))
        return row

    def _fixed(self,requested,policy,kind):
        path=self.canonical(requested,policy)
        if policy in ('python','stdlib') and path!=requested:raise StopCollection('canonical_provider_retargeted')
        info=os.lstat(path)
        if policy=='python' and info.st_mode&0o111==0:raise StopCollection('Python_not_executable')
        return self._file(path,info,kind,policy)

    def _stdlib(self):
        root=self.canonical(contract.STDLIB,'stdlib')
        if root!=contract.STDLIB:raise StopCollection('stdlib_root_retargeted')
        self._stdlib_ancestors=self.rows[-1]['observations']
        root_fd=self.open_canonical(root,directory=True)
        def visit(fd,relative,depth):
            self.check()
            if depth>=MAX_DEPTH:raise StopCollection('stdlib_relative_depth')
            before=os.fstat(fd)
            if not stat.S_ISDIR(before.st_mode) or not self.safe_owner_mode(before):raise StopCollection('stdlib_directory_policy')
            path=root+('/'+relative if relative else '')
            with os.scandir(fd) as items:
                while True:
                    self.check()
                    if self.entries>=MAX_ENTRIES:raise StopCollection('entry_budget')
                    try:item=next(items)
                    except StopIteration:break
                    self.entry();child=relative+'/'+item.name if relative else item.name
                    full=root+'/'+child
                    if not contract._path(full):raise StopCollection('stdlib_name_capacity')
                    info=os.stat(item.name,dir_fd=fd,follow_symlinks=False)
                    if full==contract.RELOCATABLE_DATA and not stat.S_ISREG(info.st_mode):
                        raise StopCollection('relocatable_data_must_be_ordinary_file')
                    if stat.S_ISDIR(info.st_mode):
                        if not self.safe_owner_mode(info):raise StopCollection('stdlib_child_directory_policy')
                        child_fd=os.open(item.name,os.O_RDONLY|os.O_DIRECTORY|os.O_NOFOLLOW|os.O_CLOEXEC,dir_fd=fd)
                        try:
                            if identity(os.fstat(child_fd))!=identity(info):raise StopCollection('stdlib_child_directory_changed')
                            visit(child_fd,child,depth+1)
                        finally:os.close(child_fd)
                    elif stat.S_ISREG(info.st_mode):self._file(full,info,'stdlib_file','stdlib',fd,item.name)
                    elif stat.S_ISLNK(info.st_mode):
                        target=os.readlink(item.name,dir_fd=fd)
                        if len(target)>512 or not target.isascii() or not self.safe_owner_mode(info,True):raise StopCollection('stdlib_link_policy')
                        after=os.stat(item.name,dir_fd=fd,follow_symlinks=False)
                        if identity(after)!=identity(info):raise StopCollection('stdlib_link_changed')
                        self._stdlib_links.append(dict(source=full,target=target,metadata_only=True,
                          identity_before=list(identity(info)),identity_after=list(identity(after))))
                    else:raise StopCollection('stdlib_special_entry')
            after=os.fstat(fd)
            if identity(after)!=identity(before):raise StopCollection('stdlib_directory_changed')
            self._directories[path]=dict(identity_before=list(identity(before)),identity_after=list(identity(after)))
        try:visit(root_fd,'',0)
        finally:os.close(root_fd)

    def _provider(self,name):
        self.check()
        if not contract._soname(name):raise StopCollection('NEEDED_single_basename_required')
        # One canonical provider per SONAME; every alias and file is rechecked
        # by snapshot before any complete profile is returned. No rehash/reset.
        if name in self._providers:return self._providers[name]
        requested=contract.LIBROOT+'/'+name
        path=self.canonical(requested,'oslib')
        if name in self._providers and self._providers[name]!=path:raise StopCollection('provider_alias_changed')
        kind='elf_interpreter' if requested==contract.LOADER else 'os_library'
        if kind=='elf_interpreter' and path!=contract.LOADER:raise StopCollection('loader_canonical_retargeted')
        row=self._file(path,os.lstat(path),kind,'oslib')
        if self._parsed[path]['soname']!=name:raise StopCollection('provider_SONAME_mismatch')
        if requested not in row['destinations']:row['destinations'].append(requested)
        self._providers[name]=path
        return path

    def _auxiliary_ancestors(self):
        """Hold only /, /etc, /etc/python3.12; no scan or directory-root policy."""
        descriptors=[];observations=[]
        flags=os.O_RDONLY|os.O_DIRECTORY|os.O_NOFOLLOW|os.O_CLOEXEC
        try:
            for path in ('/','/etc','/etc/python3.12'):
                self.check()
                if path not in self.seen_paths:self.entry();self.seen_paths.add(path)
                before=os.lstat('/') if path=='/' else os.stat(path.rsplit('/',1)[-1],dir_fd=descriptors[-1],follow_symlinks=False)
                if not stat.S_ISDIR(before.st_mode) or before.st_uid!=0 or stat.S_IMODE(before.st_mode)&0o022:
                    raise StopCollection('auxiliary_source_ancestor_root_directory_mode')
                fd=os.open('/',flags) if path=='/' else os.open(path.rsplit('/',1)[-1],flags,dir_fd=descriptors[-1])
                descriptors.append(fd);opened=os.fstat(fd)
                if identity(opened)!=identity(before):raise StopCollection('auxiliary_source_ancestor_open_identity')
                observations.append(dict(path=path,identity_before=list(identity(before)),identity_opened=list(identity(opened))))
            return descriptors,observations
        except BaseException:
            for fd in reversed(descriptors):os.close(fd)
            raise

    def _auxiliary_ancestor_bookends(self,descriptors,observations):
        for index,(fd,observed) in enumerate(zip(descriptors,observations)):
            self.check();path=observed['path']
            named=os.lstat('/') if index==0 else os.stat(path.rsplit('/',1)[-1],dir_fd=descriptors[index-1],follow_symlinks=False)
            after=list(identity(os.fstat(fd)));name_after=list(identity(named))
            if after!=observed['identity_before'] or name_after!=observed['identity_before']:
                raise StopCollection('auxiliary_source_ancestor_bookend_changed')
            observed.update(identity_fd_after=after,identity_name_after=name_after)

    def _fixed_auxiliary_source(self):
        """Hash the one named package Python SOURCE without executing/interpreting it."""
        self.check();path=contract.AUXILIARY_SOURCE
        if path!='/etc/python3.12/sitecustomize.py':raise StopCollection('auxiliary_source_fixed_literal')
        descriptors,observations=self._auxiliary_ancestors()
        try:
            if path not in self.seen_paths:self.entry();self.seen_paths.add(path)
            parent=descriptors[-1];name='sitecustomize.py'
            before=os.stat(name,dir_fd=parent,follow_symlinks=False)
            row=self._file(path,before,contract.AUXILIARY_KIND,'fixed_python_source',parent,name)
            self._auxiliary_ancestor_bookends(descriptors,observations)
            self._auxiliary_certificate=dict(schema='ironleaf-fixed-python-source-certificate-v1',
              source=path,kind=contract.AUXILIARY_KIND,role='python_source',bytes=row['bytes'],sha256=row['sha256'],
              whole_file_hash_complete=True,source_safety_attested=False,runtime_dependency_seed=False,
              ancestors=observations,**{key:row[key] for key in ('identity_before','identity_opened','identity_fd_after','identity_name_after')})
            return path
        finally:
            for fd in reversed(descriptors):os.close(fd)

    def _auxiliary_late(self):
        self.check();certificate=self._auxiliary_certificate
        if certificate is None:raise StopCollection('auxiliary_source_missing_certificate')
        descriptors,observations=self._auxiliary_ancestors();fd=None
        try:
            if [row['identity_before'] for row in observations]!=[row['identity_before'] for row in certificate['ancestors']]:
                raise StopCollection('auxiliary_source_ancestor_late_change')
            name='sitecustomize.py';parent=descriptors[-1]
            before=os.stat(name,dir_fd=parent,follow_symlinks=False)
            expected=self._files[contract.AUXILIARY_SOURCE]['identity_before']
            if list(identity(before))!=expected:raise StopCollection('auxiliary_source_name_late_change')
            fd=os.open(name,os.O_RDONLY|os.O_NOFOLLOW|os.O_CLOEXEC|os.O_NONBLOCK,dir_fd=parent)
            if list(identity(os.fstat(fd)))!=expected:raise StopCollection('auxiliary_source_open_late_change')
            self._auxiliary_ancestor_bookends(descriptors,observations)
            if list(identity(os.stat(name,dir_fd=parent,follow_symlinks=False)))!=expected or list(identity(os.fstat(fd)))!=expected:
                raise StopCollection('auxiliary_source_file_late_bookend_change')
            certificate['identity_late']=list(identity(os.fstat(fd)))
            for old,late in zip(certificate['ancestors'],observations):
                old.update(identity_late=late['identity_fd_after'],identity_name_late=late['identity_name_after'])
        finally:
            if fd is not None:os.close(fd)
            for descriptor in reversed(descriptors):os.close(descriptor)

    def _collect_declared_alias_dependencies(self):
        self.check()
        for link in self._stdlib_links:
            self.check();source=link['source']
            if source not in (contract.LIBRARY_ALIAS,contract.SOURCE_ALIAS):continue
            if link['identity_before'][3]!=0:raise StopCollection('declared_alias_source_not_root_owned')
            if source==contract.LIBRARY_ALIAS:
                if link['target']!=contract.LIBRARY_LITERAL:raise StopCollection('declared_library_alias_literal_changed')
                requested=contract.LIBROOT+'/'+contract.LIBRARY_REQUESTED_BASENAME
                provider=self.canonical(requested,'oslib')
                row=self._file(provider,os.lstat(provider),'os_library','oslib')
                soname=self._parsed[provider]['soname']
                if not contract._soname(soname):raise StopCollection('declared_alias_library_SONAME_required')
                if self._provider(soname)!=provider:raise StopCollection('declared_alias_library_SONAME_provider_mismatch')
                if requested not in row['destinations']:row['destinations'].append(requested)
                role='native_library'
                if self._files[provider]['identity_before'][3]!=0:raise StopCollection('declared_alias_library_not_root_owned')
            else:
                if link['target']!=contract.AUXILIARY_SOURCE:raise StopCollection('declared_source_alias_literal_changed')
                requested=provider=self._fixed_auxiliary_source();role='python_source';soname=None
            self._declared_alias_bindings.append(dict(source=source,literal_target=link['target'],role=role,
              requested_path=requested,provider=provider,soname=soname))

    def _resolve(self):
        queue=[path for path,row in self._files.items() if row['kind'] in ('python_executable','stdlib_elf')]
        queue.extend(binding['provider'] for binding in self._declared_alias_bindings if binding['role']=='native_library')
        for name in self._spec['native_seed_sonames']:queue.append(self._provider(name))
        seen=set()
        while queue:
            self.check();path=queue.pop(0)
            if path in seen:continue
            seen.add(path);elf=self._parsed[path]
            if elf['interp']:
                provider=self._provider('ld-linux-x86-64.so.2')
                self._files[provider]['kind']='elf_interpreter'
                if contract.INTERP not in self._files[provider]['destinations']:self._files[provider]['destinations'].append(contract.INTERP)
                queue.append(provider)
            for name in elf['needed']:queue.append(self._provider(name))

    def _inspect_python(self,spec):
        self.check();self._spec_check(spec)
        if self._python_done:raise StopCollection('Python_profile_already_collected')
        self._spec=json.loads(json.dumps(spec))
        if self._docker_tool is None:raise StopCollection('Docker_tool_proof_required_first')
        self._mount_before=self._read_mountinfo()
        self._fixed(contract.PYTHON,'python','python_executable');self._stdlib()
        self._collect_declared_alias_dependencies();self._python_done=True
        self._resolve();return self.snapshot()

    def _augment_native(self,spec):
        self.check();self._spec_check(spec)
        if not self._python_done:raise StopCollection('Python_profile_missing')
        old=self._spec
        if spec['controller_sha256']!=old['controller_sha256'] or spec['required_imports']!=old['required_imports']:
            raise StopCollection('controller_binding_changed')
        if not set(old['native_seed_sonames'])<=set(spec['native_seed_sonames']):raise StopCollection('native_seed_narrowing')
        if old['native_seed_context'] is not None and old['native_seed_context']!=spec['native_seed_context']:
            raise StopCollection('JRE_context_changed')
        self._spec=json.loads(json.dumps(spec));self._resolve();return self.snapshot()

    def _snapshot(self):
        self.check()
        if not self._python_done:raise StopCollection('Python_profile_missing')
        if self.canonical(contract.STDLIB,'stdlib')!=contract.STDLIB:raise StopCollection('stdlib_root_late_retargeted')
        late_ancestors=self.rows[-1]['observations']
        if late_ancestors!=self._stdlib_ancestors:raise StopCollection('stdlib_ancestor_late_change')
        for link in self._stdlib_links:
            self.check();path=link['source'];before=os.lstat(path)
            if list(identity(before))!=link['identity_before']:raise StopCollection('stdlib_link_late_change')
            target=os.readlink(path);after=os.lstat(path)
            if target!=link['target'] or list(identity(after))!=link['identity_before']:raise StopCollection('stdlib_link_late_change')
            link['identity_late']=list(identity(after))
        for path,expected in self._directories.items():
            self.check();fd=self.open_canonical(path,directory=True)
            try:
                late=list(identity(os.fstat(fd)))
                if late!=expected['identity_before']:raise StopCollection('stdlib_directory_late_change')
                expected['identity_late']=late
            finally:os.close(fd)
        for path,certificate in self._data_certificates.items():
            parent=self._directories.get(certificate['parent_source'])
            if parent is None or parent['identity_late']!=certificate['parent_identity_before']:
                raise StopCollection('relocatable_data_parent_late_identity')
            certificate['parent_identity_late']=parent['identity_late']
        for path,row in self._files.items():
            if path==contract.AUXILIARY_SOURCE:
                self._auxiliary_late();continue
            self.check();fd=self.open_canonical(path)
            try:
                if list(identity(os.fstat(fd)))!=row['identity_before'] or list(identity(os.lstat(path)))!=row['identity_before']:
                    raise StopCollection('provider_late_change')
                if path in self._data_certificates:
                    self._data_certificates[path]['identity_late']=list(identity(os.fstat(fd)))
                    if self._data_certificates[path]['identity_late']!=row['identity_before']:
                        raise StopCollection('relocatable_data_file_late_identity')
            finally:os.close(fd)
        for name,expected in self._providers.items():
            if self.canonical(contract.LIBROOT+'/'+name,'oslib')!=expected:raise StopCollection('provider_alias_late_change')
        for binding in self._declared_alias_bindings:
            self.check()
            if binding['role']=='native_library' and self.canonical(binding['requested_path'],'oslib')!=binding['provider']:
                raise StopCollection('declared_alias_library_late_retarget')
        objects=[]
        for path,value in sorted(self._parsed.items()):
            elf={k:v for k,v in value.items() if k!='needed'}
            elf.update(source=path,needed=[dict(soname=name,provider=self._providers[name],requested_path=contract.LIBROOT+'/'+name) for name in value['needed']])
            objects.append(elf)
        spec=self._spec
        result=dict(schema=contract.SCHEMA,status='COLLECTED_DECLARED_ELF_CLOSURE',spec_sha256=contract.spec_sha256(spec),
          elf_parser_sha256=contract.ELF_PARSER_SHA256,
          controller_sha256=spec['controller_sha256'],required_imports=spec['required_imports'],python_executable=contract.PYTHON,
          stdlib_root=contract.STDLIB,os_library_root=contract.LIBROOT,stdlib_scope='complete_bounded_tree',
          nonloader_data_policy=spec['nonloader_data_policy'],
          amd64_plt_policy=spec['amd64_plt_policy'],
          declared_alias_dependency_policy=spec['declared_alias_dependency_policy'],
          declared_alias_bindings=self._declared_alias_bindings,
          auxiliary_python_source_certificates=[] if self._auxiliary_certificate is None else [self._auxiliary_certificate],
          native_seed_context=spec['native_seed_context'],native_seed_bindings=[dict(soname=name,provider=self._providers[name],requested_path=contract.LIBROOT+'/'+name) for name in spec['native_seed_sonames']],
          collector=dict(effective_uid=os.geteuid(),entries=self.entries,body_read_bytes=self.read_bytes,elapsed_seconds=time.monotonic()-self.started,
            ancestor_checks_pass=True,directory_bookends_pass=True),files=sorted(self._files.values(),key=lambda row:row['source']),elf_objects=objects,
          stdlib_links_metadata_only=sorted(self._stdlib_links,key=lambda row:row['source']),runtime_admitted=False,provenance_attested=False,reference_attempt_started=False)
        result['relocatable_data_certificates']=[self._data_certificates[path] for path in sorted(self._data_certificates)]
        result['stdlib_directories']=[dict(source=path,**ids) for path,ids in sorted(self._directories.items())]
        result['stdlib_ancestor_observations']=self._stdlib_ancestors
        result['stdlib_ancestor_late_observations']=late_ancestors
        result['docker_tool']=self._docker_tool
        after=self._read_mountinfo()
        if self._mount_before['relevant_sha256']!=after['relevant_sha256']:raise StopCollection('stdlib_mount_view_changed')
        result['host_mountinfo']=dict(before=self._mount_before,after=after)
        result['collector']['body_read_bytes']=self.read_bytes
        result['collector']['entries']=self.entries
        result['collector']['elapsed_seconds']=time.monotonic()-self.started
        result=json.loads(json.dumps(result));result['manifest_sha256']=contract.profile_sha256(result)
        contract.validate_profile(result,spec);self.check();return result

