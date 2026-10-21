"""SOURCE-ONLY pure profile codec/consumer API. No I/O, inspection or staging."""
import hashlib
import json
import re
import stat

SCHEMA='ironleaf-host-python-profile-v3'
ELF_PARSER_SHA256='3eab7267dbbe31ea1c1b0d78f1364077463455f5610cb81b331b3b4beb7391bd'
PYTHON='/usr/bin/python3.12'
STDLIB='/usr/lib/python3.12'
LIBROOT='/usr/lib/x86_64-linux-gnu'
INTERP='/lib64/ld-linux-x86-64.so.2'
LOADER=LIBROOT+'/ld-linux-x86-64.so.2'
MAX_ENTRIES=2048
MAX_READ=536870912
MAX_REPORT=1048576
MAX_DEPTH=16
MAX_ELF_OBJECTS=128
DOCKER='/usr/bin/docker'
MAX_DOCKER=67108864
MAX_MOUNTINFO=65536
CANDIDATE_IMPORTS=tuple(sorted(('argparse','ast','base64','contextlib','dataclasses','datetime',
 'errno','gzip','hashlib','io','ipaddress','json','math','os','pathlib','re','resource',
 'selectors','signal','socket','stat','struct','subprocess','sys','tarfile','time',
 'types','urllib.parse','urllib.request','uuid','zlib')))
FILE_KINDS={'python_executable','stdlib_file','stdlib_elf','os_library','elf_interpreter'}
ELF_KINDS=FILE_KINDS-{'stdlib_file'}

class ProfileError(ValueError):pass

def _need(ok,reason):
    if not ok:raise ProfileError(reason)

def _sha(value):return isinstance(value,str) and re.fullmatch('[0-9a-f]{64}',value) is not None

def _path(value):
    return (isinstance(value,str) and len(value)<=512 and
      re.fullmatch(r'/[A-Za-z0-9_./+\-]+',value) is not None and
      len(value.split('/')[1:])<=MAX_DEPTH and
      all(p not in ('','.','..') for p in value.split('/')[1:]))

def _library(value):return _path(value) and value.startswith(LIBROOT+'/') and '/' not in value[len(LIBROOT)+1:]

def _soname(value):
    return isinstance(value,str) and len(value)<=128 and re.fullmatch(r'[A-Za-z0-9_+.-]+\.so(?:\.[0-9]+)*',value) is not None and '..' not in value

def _json(value):return json.dumps(value,sort_keys=True,separators=(',',':'),ensure_ascii=True,allow_nan=False).encode('ascii')

def make_spec(controller_sha256,required_imports,*,native_seed_sonames=(),jre_archive_sha256=None,jre_elf_manifest_sha256=None):
    """Bind ROOT-reviewed controller bytes/imports; does not extract or prove AST."""
    _need(_sha(controller_sha256),'controller_sha256')
    _need(isinstance(required_imports,(list,tuple)) and 0<len(required_imports)<=len(CANDIDATE_IMPORTS),'required_imports')
    _need(all(isinstance(v,str) for v in required_imports),'required_import_types')
    _need(len(set(required_imports))==len(required_imports) and set(required_imports)<=set(CANDIDATE_IMPORTS),'import_contract_widening')
    _need(isinstance(native_seed_sonames,(list,tuple)) and len(native_seed_sonames)<=64 and all(_soname(v) for v in native_seed_sonames),'native_seed_names')
    _need(len(set(native_seed_sonames))==len(native_seed_sonames),'duplicate_native_seed')
    context=None
    if native_seed_sonames or jre_archive_sha256 is not None or jre_elf_manifest_sha256 is not None:
        _need(_sha(jre_archive_sha256) and _sha(jre_elf_manifest_sha256),'native_seed_JRE_binding')
        context=dict(jre_archive_sha256=jre_archive_sha256,jre_elf_manifest_sha256=jre_elf_manifest_sha256)
    return dict(schema=SCHEMA,controller_sha256=controller_sha256,required_imports=sorted(required_imports),
      elf_parser_sha256=ELF_PARSER_SHA256,
      python_executable=PYTHON,stdlib_root=STDLIB,os_library_root=LIBROOT,
      interpreter_literal=INTERP,interpreter_provider=LOADER,stdlib_scope='complete_bounded_tree',
      native_seed_sonames=sorted(native_seed_sonames),native_seed_context=context,
      mount_strategy='live_root_owned_stdlib',
      mount_limits=dict(binds=256,argv_UTF8_bytes=262144,mountinfo_bytes=65536,mountpoint_nodes=128),
      limits=dict(entries=MAX_ENTRIES,body_read_bytes=MAX_READ,depth=MAX_DEPTH,report_bytes=MAX_REPORT,
        ELF_objects=MAX_ELF_OBJECTS,work_seconds=58,total_seconds=60))

def spec_sha256(spec):return hashlib.sha256(_json(spec)).hexdigest()

def profile_sha256(profile):
    """Metadata digest only; never a publisher/runtime attestation."""
    return hashlib.sha256(_json({k:v for k,v in profile.items() if k!='manifest_sha256'})).hexdigest()

def _identity(row,euid):
    identities=[row.get(k) for k in ('identity_before','identity_opened','identity_fd_after','identity_name_after')]
    _need(all(isinstance(v,list) and len(v)==9 and all(type(x) is int for x in v) for v in identities),'identity_shape')
    before=identities[0]
    _need(all(v==before for v in identities[1:]),'file_bookend_identity')
    _need(stat.S_ISREG(before[2]) and before[5]==1,'ordinary_single_link')
    _need(before[3] in (0,euid) and stat.S_IMODE(before[2])&0o022==0,'file_owner_mode')
    _need(type(row.get('bytes')) is int and 0<=row['bytes']<=MAX_READ and before[6]==row['bytes'],'file_size')

def _mountinfo_receipt(receipt,euid):
    _need(isinstance(receipt,dict) and receipt.get('logical_source')=='/proc/self/mountinfo','mountinfo_source')
    _need(type(receipt.get('bytes')) is int and 0<receipt['bytes']<=MAX_MOUNTINFO and _sha(receipt.get('sha256')),'mountinfo_size_hash')
    identities=[receipt.get(k) for k in ('identity_before','identity_opened','identity_fd_after','identity_name_after')]
    _need(all(isinstance(v,list) and len(v)==9 and all(type(x) is int for x in v) for v in identities),'mountinfo_identity_shape')
    _need(all(v==identities[0] for v in identities[1:]),'mountinfo_bookend')
    info=identities[0]
    _need(stat.S_ISREG(info[2]) and info[5]==1 and info[3] in (0,euid) and stat.S_IMODE(info[2])&0o022==0,'mountinfo_owner_mode')
    relevant=receipt.get('relevant_mounts')
    _need(isinstance(relevant,list) and relevant and receipt.get('no_nested_mounts') is True,'mountinfo_scope')
    _need(receipt.get('relevant_sha256')==hashlib.sha256(_json(relevant)).hexdigest(),'mountinfo_relevant_hash')
    _need(any(row.get('mountpoint')=='/' for row in relevant),'mountinfo_root_missing')
    for row in relevant:
        mountpoint=row.get('mountpoint')
        _need(isinstance(mountpoint,str) and not mountpoint.startswith(STDLIB+'/'),'stdlib_nested_mount')
        _need(mountpoint=='/' or mountpoint==STDLIB or STDLIB.startswith(mountpoint.rstrip('/')+'/'),'irrelevant_mount_receipt')

def validate_profile(profile,spec):
    """Validate reported closed metadata, not its truth, provenance or execution."""
    _need(isinstance(spec,dict),'spec_type')
    context=spec.get('native_seed_context')
    _need(context is None or isinstance(context,dict),'native_seed_context')
    expected=make_spec(spec.get('controller_sha256'),spec.get('required_imports'),native_seed_sonames=spec.get('native_seed_sonames',()),
      jre_archive_sha256=None if context is None else context.get('jre_archive_sha256'),
      jre_elf_manifest_sha256=None if context is None else context.get('jre_elf_manifest_sha256'))
    _need(spec==expected,'spec_changed')
    _need(isinstance(profile,dict) and len(_json(profile))+1<=MAX_REPORT,'profile_size')
    _need(profile.get('schema')==SCHEMA and profile.get('status')=='COLLECTED_DECLARED_ELF_CLOSURE','profile_status')
    _need(profile.get('spec_sha256')==spec_sha256(spec),'spec_binding')
    _need(profile.get('controller_sha256')==spec['controller_sha256'] and profile.get('required_imports')==spec['required_imports'],'controller_binding')
    _need(profile.get('elf_parser_sha256')==ELF_PARSER_SHA256,'ELF_parser_source_binding')
    _need(profile.get('native_seed_context')==spec['native_seed_context'],'native_seed_context_binding')
    _need(profile.get('python_executable')==PYTHON and profile.get('stdlib_root')==STDLIB and profile.get('os_library_root')==LIBROOT,'profile_roots')
    _need(profile.get('stdlib_scope')=='complete_bounded_tree','stdlib_scope')
    for key in ('runtime_admitted','provenance_attested','reference_attempt_started'):
        _need(profile.get(key) is False,'qualification_flag_'+key)
    c=profile.get('collector');_need(isinstance(c,dict),'collector')
    _need(type(c.get('effective_uid')) is int and c['effective_uid']>=0,'effective_uid')
    _need(type(c.get('entries')) is int and 0<c['entries']<=MAX_ENTRIES,'entry_budget')
    _need(type(c.get('body_read_bytes')) is int and 0<c['body_read_bytes']<=MAX_READ,'read_budget')
    _need(type(c.get('elapsed_seconds')) in (int,float) and 0<=c['elapsed_seconds']<60,'deadline')
    _need(c.get('ancestor_checks_pass') is True and c.get('directory_bookends_pass') is True,'directory_policy')
    tool=profile.get('docker_tool');_need(isinstance(tool,dict) and tool.get('source')==DOCKER,'Docker_tool_source')
    _need(_sha(tool.get('sha256')) and tool.get('ancestor_checks_pass') is True,'Docker_tool_hash_policy')
    _identity(tool,c['effective_uid'])
    _need(tool.get('identity')==tool['identity_before'],'Docker_tool_identity_alias')
    _need(0<tool['bytes']<=MAX_DOCKER and tool['identity_before'][3]==0 and tool['identity_before'][2]&0o111!=0,'Docker_tool_root_executable_size')
    mounts=profile.get('host_mountinfo');_need(isinstance(mounts,dict),'host_mountinfo')
    _mountinfo_receipt(mounts.get('before'),c['effective_uid']);_mountinfo_receipt(mounts.get('after'),c['effective_uid'])
    _need(mounts['before']['relevant_sha256']==mounts['after']['relevant_sha256'],'host_mountinfo_changed')
    rows=profile.get('files');_need(isinstance(rows,list) and 0<len(rows)<=MAX_ENTRIES,'files')
    files={}
    for row in rows:
        _need(isinstance(row,dict) and _path(row.get('source')) and row.get('kind') in FILE_KINDS,'file_descriptor')
        source=row['source'];kind=row['kind'];_need(source not in files,'duplicate_canonical_source')
        _need(_sha(row.get('sha256')),'file_sha256');_identity(row,c['effective_uid'])
        if kind=='python_executable':_need(source==PYTHON,'Python_source')
        elif kind in ('stdlib_file','stdlib_elf'):_need(source.startswith(STDLIB+'/'),'stdlib_source')
        elif kind=='elf_interpreter':_need(source==LOADER,'interpreter_source')
        else:_need(_library(source),'OS_library_source')
        destinations=row.get('destinations')
        _need(isinstance(destinations,list) and 0<len(destinations)<=64 and all(_path(v) for v in destinations) and len(set(destinations))==len(destinations),'destinations')
        if kind in ('python_executable','stdlib_file','stdlib_elf'):_need(destinations==[source],'provider_destination')
        files[source]=row
    _need(PYTHON in files and files[PYTHON]['kind']=='python_executable','missing_python')
    _need(files[PYTHON]['identity_before'][2]&0o111!=0,'Python_not_executable')
    _need(any(row['source'].startswith(STDLIB+'/') for row in rows),'missing_stdlib')
    directories=profile.get('stdlib_directories');_need(isinstance(directories,list) and directories,'stdlib_directories')
    directory_paths=set()
    for directory in directories:
        _need(isinstance(directory,dict) and _path(directory.get('source')),'stdlib_directory_descriptor')
        path=directory['source'];_need(path==STDLIB or path.startswith(STDLIB+'/'),'stdlib_directory_root')
        _need(path not in directory_paths and path not in files,'stdlib_directory_duplicate')
        ids=[directory.get(k) for k in ('identity_before','identity_after','identity_late')]
        _need(all(isinstance(v,list) and len(v)==9 and all(type(x) is int for x in v) for v in ids),'directory_identity_shape')
        _need(ids[0]==ids[1]==ids[2] and stat.S_ISDIR(ids[0][2]),'directory_bookends')
        _need(ids[0][3] in (0,c['effective_uid']) and stat.S_IMODE(ids[0][2])&0o022==0,'directory_owner_mode')
        directory_paths.add(path)
    _need(STDLIB in directory_paths,'stdlib_root_directory_missing')
    for row in rows:
        if row['kind'] in ('stdlib_file','stdlib_elf'):_need(row['source'].rsplit('/',1)[0] in directory_paths,'stdlib_file_parent_missing')
    for path in directory_paths-{STDLIB}:_need(path.rsplit('/',1)[0] in directory_paths,'stdlib_directory_parent_missing')
    links=profile.get('stdlib_links_metadata_only');_need(isinstance(links,list),'stdlib_links')
    link_paths=set()
    for link in links:
        _need(isinstance(link,dict) and _path(link.get('source')) and link['source'].startswith(STDLIB+'/'),'stdlib_link_source')
        path=link['source'];_need(path not in link_paths and path not in files and path not in directory_paths,'stdlib_link_duplicate')
        _need(path.rsplit('/',1)[0] in directory_paths and link.get('metadata_only') is True,'stdlib_link_parent')
        target=link.get('target');_need(isinstance(target,str) and 0<len(target)<=512 and target.isascii(),'stdlib_link_target')
        before,after=link.get('identity_before'),link.get('identity_after')
        _need(link.get('identity_late')==before,'stdlib_link_late_identity')
        _need(isinstance(before,list) and len(before)==9 and all(type(v) is int for v in before) and before==after,'stdlib_link_identity')
        _need(stat.S_ISLNK(before[2]) and before[3] in (0,c['effective_uid']),'stdlib_link_owner_type')
        link_paths.add(path)
    _need(len(rows)+len(directories)+len(links)<=c['entries'],'entry_ledger')
    _need(sum(row['bytes'] for row in rows)+tool['bytes']+mounts['before']['bytes']+mounts['after']['bytes']<=c['body_read_bytes'],'read_ledger')
    objects=profile.get('elf_objects');_need(isinstance(objects,list) and 0<len(objects)<=MAX_ELF_OBJECTS,'ELF_objects')
    elfs={};allowed_destinations={source:{source} for source in files};edges={};provider_for_name={}
    for elf in objects:
        _need(isinstance(elf,dict) and elf.get('source') in files,'ELF_source')
        source=elf['source'];_need(source not in elfs and files[source]['kind'] in ELF_KINDS,'ELF_duplicate_or_kind')
        _need(elf.get('elf_class')==64 and elf.get('machine')==62 and elf.get('byte_order')=='little' and elf.get('elf_type') in (2,3),'ELF_ABI')
        _need(elf.get('rpath') in (None,'') and elf.get('runpath') in (None,''),'dynamic_search_path')
        _need(elf.get('unsupported_dynamic_tags')==[],'unsupported_dynamic_edges')
        interp=elf.get('interp');_need(interp in (None,INTERP),'interpreter_literal')
        links=[]
        if interp:
            _need(LOADER in files and files[LOADER]['kind']=='elf_interpreter','missing_loader')
            allowed_destinations[LOADER].add(INTERP);links.append(LOADER)
        needed=elf.get('needed');_need(isinstance(needed,list) and len(needed)<=64,'DT_NEEDED_count')
        seen=set()
        for dependency in needed:
            _need(isinstance(dependency,dict) and _soname(dependency.get('soname')),'DT_NEEDED_name')
            name=dependency['soname'];provider=dependency.get('provider')
            _need(name not in seen and provider in files and files[provider]['kind'] in ('os_library','elf_interpreter'),'DT_NEEDED_provider')
            _need(dependency.get('requested_path')==LIBROOT+'/'+name,'DT_NEEDED_single_candidate')
            _need(provider_for_name.get(name,provider)==provider,'multiple_providers_for_soname')
            provider_for_name[name]=provider
            seen.add(name);allowed_destinations[provider].add(LIBROOT+'/'+name);links.append(provider)
        edges[source]=links;elfs[source]=elf
    _need(set(elfs)=={source for source,row in files.items() if row['kind'] in ELF_KINDS},'missing_ELF_record')
    _need(elfs[PYTHON].get('interp')==INTERP,'Python_interpreter_required')
    seeds=profile.get('native_seed_bindings')
    _need(isinstance(seeds,list) and len(seeds)==len(spec['native_seed_sonames']),'native_seed_bindings')
    seed_names=set();seed_roots=[]
    for seed in seeds:
        _need(isinstance(seed,dict) and seed.get('soname') in spec['native_seed_sonames'],'native_seed_binding_name')
        name=seed['soname'];provider=seed.get('provider')
        _need(name not in seed_names and provider in elfs and files[provider]['kind'] in ('os_library','elf_interpreter'),'native_seed_provider')
        _need(seed.get('requested_path')==LIBROOT+'/'+name and elfs[provider].get('soname')==name,'native_seed_single_candidate')
        _need(provider_for_name.get(name,provider)==provider,'multiple_seed_providers_for_soname')
        provider_for_name[name]=provider
        _need(LIBROOT+'/'+name in files[provider]['destinations'],'native_seed_destination')
        seed_names.add(name);seed_roots.append(provider);allowed_destinations[provider].add(LIBROOT+'/'+name)
    _need(seed_names==set(spec['native_seed_sonames']),'native_seed_set')
    reachable=set();todo=[source for source,row in files.items() if row['kind'] in ('python_executable','stdlib_elf')]+seed_roots
    while todo:
        source=todo.pop()
        if source not in reachable:reachable.add(source);todo.extend(edges[source])
    _need(set(elfs)==reachable,'unneeded_or_disconnected_OS_provider')
    for source,row in files.items():
        _need(set(row['destinations'])<=allowed_destinations[source],'unapproved_binding_destination')
    destination_sources={}
    for source,row in files.items():
        for destination in row['destinations']:
            _need(destination_sources.get(destination,source)==source,'binding_collision')
            destination_sources[destination]=source
    destinations=sorted(destination_sources)
    _need(not any(b.startswith(a+'/') for a,b in zip(destinations,destinations[1:])),'file_directory_collision')
    for elf in elfs.values():
        for dependency in elf['needed']:
            _need(elfs[dependency['provider']].get('soname')==dependency['soname'],'DT_SONAME_mismatch')
            _need(LIBROOT+'/'+dependency['soname'] in files[dependency['provider']]['destinations'],'missing_soname_destination')
        if elf.get('interp'):_need(INTERP in files[LOADER]['destinations'],'missing_interpreter_destination')
    _need(profile.get('manifest_sha256')==profile_sha256(profile),'manifest_sha256')

def staging_bindings(profile,spec):
    """Return one row per destination. No copying, mounting or admission occurs."""
    validate_profile(profile,spec)
    return [dict(source=row['source'],destination=destination,bytes=row['bytes'],sha256=row['sha256'],kind=row['kind'],source_mode=stat.S_IMODE(row['identity_before'][2]))
      for row in sorted(profile['files'],key=lambda v:v['source']) for destination in sorted(row['destinations'])]

def elf_edges(profile,spec):
    validate_profile(profile,spec)
    return ([dict(source=elf['source'],kind='DT_NEEDED',soname=dependency['soname'],provider=dependency['provider'])
      for elf in sorted(profile['elf_objects'],key=lambda v:v['source']) for dependency in elf['needed']]+
      [dict(source=elf['source'],kind='PT_INTERP',soname=None,provider=LOADER) for elf in profile['elf_objects'] if elf.get('interp')]+
      [dict(source='JRE_EXTERNAL_SEED',kind='JRE_SEED',soname=seed['soname'],provider=seed['provider']) for seed in profile['native_seed_bindings']])


def _closed_stdlib_aliases(profile):
    files={row['source']:row for row in profile['files']}
    dirs={row['source'] for row in profile['stdlib_directories']}
    links={row['source']:row for row in profile['stdlib_links_metadata_only']}
    nodes={p:'file' for p,row in files.items() if row['kind'] in ('stdlib_file','stdlib_elf')}
    nodes.update({p:'directory' for p in dirs});nodes.update({p:'link' for p in links})
    resolved={}
    for source in links:
        # Resolve components in kernel order. Never collapse '..' across an
        # unexpanded symlink, nor accept 'file/..' as a directory traversal.
        pending=source[len(STDLIB)+1:].split('/');parts=[];hops=0;steps=0
        while pending:
            steps+=1;_need(steps<=MAX_DEPTH*(MAX_DEPTH+1),'stdlib_alias_component_budget')
            part=pending.pop(0)
            if part in ('','.'):continue
            if part=='..':
                _need(bool(parts),'stdlib_alias_escape');parts.pop();continue
            candidate=STDLIB+'/'+('/'.join(parts+[part]))
            _need(candidate in nodes,'stdlib_alias_unresolved')
            if nodes[candidate]=='link':
                hops+=1;_need(hops<=MAX_DEPTH,'stdlib_alias_hop_or_cycle')
                target=links[candidate]['target']
                if target.startswith('/'):
                    _need(target==STDLIB or target.startswith(STDLIB+'/'),'stdlib_alias_escape')
                    parts=[];tail=target[len(STDLIB):].lstrip('/')
                else:tail=target
                components=tail.split('/')
                _need(len(components)<=MAX_DEPTH,'stdlib_alias_target_depth')
                pending=components+pending
            else:
                parts.append(part)
                if pending:_need(nodes[candidate]=='directory','stdlib_alias_non_directory')
        current=STDLIB+('/'+'/'.join(parts) if parts else '')
        _need(current in nodes and nodes[current]!='link','stdlib_alias_unresolved')
        resolved[source]=current
    # Directory membership plus aliases must be an acyclic closed graph.
    adjacency={p:[] for p in nodes}
    for p in nodes:
        if p!=STDLIB:adjacency[p.rsplit('/',1)[0]].append(p)
    for p,target in resolved.items():adjacency[p].append(target)
    colors={}
    for start in nodes:
        if colors.get(start)==2:continue
        colors[start]=1;stack=[(start,iter(adjacency[start]))]
        while stack:
            p,children=stack[-1]
            try:child=next(children)
            except StopIteration:colors[p]=2;stack.pop();continue
            _need(colors.get(child)!=1,'stdlib_alias_directory_cycle')
            if colors.get(child)!=2:colors[child]=1;stack.append((child,iter(adjacency[child])))
    return resolved

def live_mount_plan(profile,spec,*,provider_bind_budget):
    """Zero-copy, data-only plan. Caller proves actual readonly/nonrecursive binds."""
    validate_profile(profile,spec)
    _need(type(provider_bind_budget) is int and 0<provider_bind_budget<=256,'provider_bind_budget')
    aliases=_closed_stdlib_aliases(profile)
    ancestors=profile.get('stdlib_ancestor_observations')
    _need(profile.get('stdlib_ancestor_late_observations')==ancestors,'stdlib_ancestor_bookends')
    _need(isinstance(ancestors,list) and [row.get('path') for row in ancestors]==['/','/usr','/usr/lib',STDLIB],'stdlib_ancestor_inventory')
    for row in ancestors:
        mode=row.get('mode')
        _need(isinstance(mode,str) and re.fullmatch('[0-7]{4}',mode) and int(mode,8)&0o022==0,'stdlib_ancestor_mode')
        _need(row.get('uid')==0 and row.get('owner_mode_collection_policy_ok') is True,'stdlib_ancestor_root_owner')
    for row in profile['files']:
        if row['kind'] in ('stdlib_file','stdlib_elf'):_need(row['identity_before'][3]==0,'stdlib_group_nonroot_file')
    for row in profile['stdlib_directories']:_need(row['identity_before'][3]==0,'stdlib_group_nonroot_directory')
    for row in profile['stdlib_links_metadata_only']:_need(row['identity_before'][3]==0,'stdlib_group_nonroot_link')
    root=next(row for row in profile['stdlib_directories'] if row['source']==STDLIB)
    mounts=[]
    for row in profile['files']:
        if row['kind'] in ('stdlib_file','stdlib_elf'):continue
        for destination in row['destinations']:
            mounts.append(dict(source=row['source'],destination=destination,kind='file',readonly=True,
              bytes=row['bytes'],sha256=row['sha256'],identity=row['identity_before']))
    mounts.append(dict(source=STDLIB,destination=STDLIB,kind='directory',readonly=True,bind_nonrecursive=True,
      identity=root['identity_before'],complete_tree_profile_sha256=profile['manifest_sha256']))
    mounts.sort(key=lambda row:row['destination'])
    _need(len(mounts)<=provider_bind_budget,'provider_bind_count_exceeds_reviewed_budget')
    directories=set();file_mountpoints=[]
    for row in mounts:
        path=row['destination'] if row['kind']=='directory' else row['destination'].rsplit('/',1)[0]
        while path and path!='/':directories.add(path);path=path.rsplit('/',1)[0]
        if row['kind']=='file':file_mountpoints.append(row['destination'])
    _need(len(directories)+len(file_mountpoints)<=128,'provider_mountpoint_node_cap')
    return dict(schema='ironleaf-live-provider-mount-plan-v1',profile_sha256=profile['manifest_sha256'],
      mounts=mounts,provider_bind_count=len(mounts),provider_bind_budget=provider_bind_budget,
      stdlib_file_count=sum(row['kind'] in ('stdlib_file','stdlib_elf') for row in profile['files']),
      stdlib_directory_count=len(profile['stdlib_directories']),closed_stdlib_aliases=aliases,
      host_mountinfo_relevant_sha256=profile['host_mountinfo']['after']['relevant_sha256'],
      new_regular_payload_copy_bytes=0,required_mountpoint_directories=sorted(directories),required_file_mountpoints=sorted(file_mountpoints),
      provider_mountpoint_node_count=len(directories)+len(file_mountpoints),
      caller_limits=dict(total_binds=256,total_argv_UTF8_bytes=262144,actual_mountinfo_bytes=65536,total_mountpoint_nodes=128),
      metadata_charge='Reserve/meter Docker image/config/writable-layer/mountpoint metadata in existing control pool; SizeRw0 does not prove zero metadata. No new payload copies or resource allowance.',
      verification='Caller must prove exact source/destination identities before+after binding, readonly and nonrecursive STDlib config, no nested mounts and same inventory view before Java. Trustedhostroot remains the same trust root as file binds; no hostile-root/write-lock attestation.',
      runtime_admitted=False,provenance_attested=False,reference_attempt_started=False)
