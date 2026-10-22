"""SOURCE-ONLY pure profile codec/consumer API. No I/O, inspection or staging."""
import base64
import hashlib
import json
import re
import stat
import struct

SCHEMA='ironleaf-host-python-profile-v6'
ELF_PARSER_SHA256='52d5e2b7ea60aef55b0f245d8a0dd67a371aba68fe4e84d60332e56684e50339'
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
RELOCATABLE_DATA=STDLIB+'/config-3.12-x86_64-linux-gnu/python.o'
DATA_KIND='stdlib_relocatable_data'
STDLIB_KINDS={'stdlib_file','stdlib_elf',DATA_KIND}
AUXILIARY_SOURCE='/etc/python3.12/sitecustomize.py'
AUXILIARY_KIND='auxiliary_python_source'
LIBRARY_ALIAS=STDLIB+'/config-3.12-x86_64-linux-gnu/libpython3.12.so'
LIBRARY_LITERAL='../../x86_64-linux-gnu/libpython3.12.so.1'
LIBRARY_REQUESTED_BASENAME='libpython3.12.so.1'
SOURCE_ALIAS=STDLIB+'/sitecustomize.py'
MAX_AUXILIARY_SOURCE=65536
FILE_KINDS={'python_executable','os_library','elf_interpreter',AUXILIARY_KIND}|STDLIB_KINDS
ELF_KINDS=(FILE_KINDS-STDLIB_KINDS-{AUXILIARY_KIND})|{'stdlib_elf'}
MAX_DATA_SECTIONS=128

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

def _same_data_policy(value,expected):
    """Exact flat policy types plus canonical JSON, never bool/int equality."""
    return (type(value) is dict and set(value)==set(expected)
      and all(type(value[key]) is type(expected[key]) for key in expected)
      and _json(value)==_json(expected))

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
      nonloader_data_policy=dict(source=RELOCATABLE_DATA,kind=DATA_KIND,role='nonloader_relocatable_data',
        root_UID=0,single_link=True,executable_mode_bits=0,elf_class=64,byte_order='little',elf_type=1,
        machine=62,e_flags=0,entry=0,program_headers=0,section_headers_max=MAX_DATA_SECTIONS,
        extended_indexes=False,runtime_dependency_seed=False),
      amd64_plt_policy=dict(address_tag=0x70000000,size_tag=0x70000001,entry_tag=0x70000003,
        certificate_schema='ironleaf-amd64-plt-structural-metadata-v1',optional_all_or_none=True,
        positive_power2_entry=True,aligned_divisible_span=True,unambiguous_executable_file_backed_LOAD=True,
        conservative_inventory_policy=True,adds_provider_edges=False,
        instruction_relocation_validation=False,loader_compatibility_attested=False),
      declared_alias_dependency_policy=dict(library_alias_source=LIBRARY_ALIAS,library_literal_target=LIBRARY_LITERAL,
        library_requested_path=LIBROOT+'/'+LIBRARY_REQUESTED_BASENAME,library_requested_basename=LIBRARY_REQUESTED_BASENAME,
        python_source_alias_source=SOURCE_ALIAS,python_source_literal_target=AUXILIARY_SOURCE,
        python_source_path=AUXILIARY_SOURCE,python_source_kind=AUXILIARY_KIND,python_source_role='python_source',
        python_source_max_bytes=MAX_AUXILIARY_SOURCE,root_UID=0,single_link=True,unsafe_mode_mask=0o022,
        arbitrary_directory_root=False,source_safety_attested=False),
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


def _validate_amd64_plt_metadata(value,total):
    """Reported structural consistency only; no loader/relocation attestation."""
    _need(type(total) is int and 64<=total<=67108864,'AMD64_PLT_file_size')
    if value is None:return
    fields={'schema','role','dt_x86_64_plt','dt_x86_64_pltsz','dt_x86_64_pltent','entry_count',
      'mapped_file_offset','file_bytes','load_segments','adds_provider_edges',
      'instruction_relocation_validation','loader_compatibility_attested'}
    _need(type(value) is dict and set(value)==fields,'AMD64_PLT_certificate_fields')
    _need(value['schema']=='ironleaf-amd64-plt-structural-metadata-v1'
      and value['role']=='processor_plt_structural_metadata' and value['adds_provider_edges'] is False
      and value['instruction_relocation_validation'] is False and value['loader_compatibility_attested'] is False,
      'AMD64_PLT_certificate_scope')
    numbers=('dt_x86_64_plt','dt_x86_64_pltsz','dt_x86_64_pltent','entry_count','mapped_file_offset','file_bytes')
    end=1<<64
    _need(all(type(value[k]) is int and 0<=value[k]<end for k in numbers),'AMD64_PLT_certificate_integer_fields')
    address,amount,entry=(value[k] for k in numbers[:3])
    _need(value['file_bytes']==total and 0<entry<=amount<=total and entry&(entry-1)==0
      and address%entry==amount%entry==0 and value['entry_count']==amount//entry,'AMD64_PLT_tuple_shape')
    _need(amount<=end-address,'AMD64_PLT_virtual_span')
    loads=value['load_segments'];_need(type(loads) is list and 1<=len(loads)<=128,'AMD64_PLT_LOAD_count')
    keys={'index','offset','vaddr','filesz','memsz','permissions','alignment'};indexes=set();checked=[]
    for segment in loads:
        _need(type(segment) is dict and set(segment)==keys
          and all(type(segment[k]) is int and 0<=segment[k]<end for k in keys),'AMD64_PLT_LOAD_descriptor')
        _need(segment['index']<128 and segment['index'] not in indexes,'AMD64_PLT_LOAD_index')
        indexes.add(segment['index']);alignment=segment['alignment']
        _need(segment['permissions']&~7==0 and segment['filesz']<=segment['memsz'],'AMD64_PLT_LOAD_flags_size')
        _need(segment['offset']<=total and segment['filesz']<=total-segment['offset']
          and segment['memsz']<=end-segment['vaddr'],'AMD64_PLT_LOAD_spans')
        _need(alignment in (0,1) or alignment&(alignment-1)==0,'AMD64_PLT_LOAD_alignment')
        _need(alignment in (0,1) or segment['vaddr']%alignment==segment['offset']%alignment,
          'AMD64_PLT_LOAD_alignment_disagreement')
        for previous in checked:
            _need(not(segment['memsz'] and previous['memsz'] and segment['vaddr']<previous['vaddr']+previous['memsz']
              and previous['vaddr']<segment['vaddr']+segment['memsz']),'AMD64_PLT_overlapping_LOAD_virtual_ranges')
        checked.append(segment)
    selected=[s for s in loads if s['vaddr']<=address and address+amount<=s['vaddr']+s['filesz']]
    _need(len(selected)==1 and selected[0]['permissions']&1!=0,'AMD64_PLT_executable_unambiguous_LOAD')
    offset=selected[0]['offset']+address-selected[0]['vaddr']
    _need(value['mapped_file_offset']==offset and offset<=total and amount<=total-offset,'AMD64_PLT_file_mapping_binding')


def _data_layout(layout,total):
    """Validate reported DATA certificate shape, never execute or link it."""
    fields={'schema','role','elf_class','byte_order','elf_type','machine','e_flags','e_entry',
      'header_hex','header_prefix_sha256','program_header_offset','program_header_entry_bytes',
      'program_header_count','section_header_offset','section_header_entry_bytes','section_count',
      'section_name_index','section_table_sha256','section_name_table_sha256','section_name_table_hex','sections','runtime_dependency_seed'}
    _need(isinstance(layout,dict) and set(layout)==fields,'data_layout_fields')
    _need(all(type(layout[k]) is int for k in ('elf_class','elf_type','machine','e_flags','e_entry',
      'program_header_offset','program_header_entry_bytes','program_header_count','section_header_offset',
      'section_header_entry_bytes','section_count','section_name_index')),'data_layout_integer_fields')
    _need(layout['schema']=='ironleaf-nonloader-relocatable-layout-v1'
      and layout['role']=='nonloader_relocatable_data' and layout['runtime_dependency_seed'] is False,'data_layout_role')
    _need(layout['elf_class']==64 and layout['byte_order']=='little' and layout['elf_type']==1
      and layout['machine']==62 and layout['e_flags']==layout['e_entry']==0,'data_layout_ABI')
    encoded=layout['header_hex']
    _need(isinstance(encoded,str) and re.fullmatch('[0-9a-f]{128}',encoded),'data_header_hex')
    header=bytes.fromhex(encoded)
    _need(layout['header_prefix_sha256']==hashlib.sha256(header).hexdigest(),'data_header_prefix_hash')
    ident,kind,machine,version,entry,phoff,shoff,flags,ehsize,phentsize,phnum,shentsize,shnum,shstrndx=struct.unpack('<16sHHIQQQIHHHHHH',header)
    _need(ident[:7]==b'\x7fELF\x02\x01\x01' and ident[7] in (0,3) and ident[8]==0 and not any(ident[9:])
      and version==1 and kind==1 and machine==62 and flags==entry==0 and ehsize==64,'data_header_ABI')
    _need(phoff==phentsize==phnum==0 and layout['program_header_offset']==layout['program_header_entry_bytes']
      ==layout['program_header_count']==0,'data_no_program_headers')
    _need(64<=total<=67108864 and 2<=shnum<=MAX_DATA_SECTIONS and 0<shstrndx<shnum
      and shentsize==64 and 64<=shoff<=total and shoff%8==0 and shnum*64<=total-shoff,'data_section_header_bounds')
    _need(layout['section_header_offset']==shoff and layout['section_header_entry_bytes']==64
      and layout['section_count']==shnum and layout['section_name_index']==shstrndx,'data_section_header_binding')
    _need(_sha(layout['section_table_sha256']) and _sha(layout['section_name_table_sha256']),'data_section_hashes')
    sections=layout['sections'];_need(isinstance(sections,list) and len(sections)==shnum,'data_sections')
    keys={'index','name','name_index','type','flags','address','offset','bytes','link','info','alignment','entry_bytes'}
    numeric=keys-{'name'}
    _need(all(isinstance(row,dict) and set(row)==keys and all(type(row[k]) is int and 0<=row[k]<1<<64 for k in numeric)
      and all(row[k]<1<<32 for k in ('name_index','type','link','info')) for row in sections),'data_section_descriptor_shape')
    intervals=[(0,64),(shoff,shoff+shnum*64)]
    for index,row in enumerate(sections):
        _need(isinstance(row,dict) and set(row)==keys and all(type(row[k]) is int and 0<=row[k]<1<<64 for k in numeric),
          'data_section_descriptor')
        _need(row['index']==index and isinstance(row['name'],str) and len(row['name'])<=256
          and (not row['name'] or re.fullmatch(r'[A-Za-z0-9._+\-]+',row['name'])),'data_section_index_name')
        if index==0:
            _need(all(row[k]==0 for k in numeric) and row['name']=='','data_section0_no_extensions');continue
        kind=row['type'];length=row['bytes'];offset=row['offset'];alignment=row['alignment'];entsize=row['entry_bytes']
        _need(kind in (1,2,3,4,7,8,9) and row['flags']&~(1|2|4|0x10|0x20|0x40|0x400)==0
          and row['address']==0,'data_section_kind_flags_address')
        _need(alignment<=67108864 and (alignment in (0,1) or alignment&(alignment-1)==0)
          and row['link']<shnum and (not row['flags']&0x40 or row['info']<shnum),'data_section_alignment_link')
        if kind==8:
            _need(offset<=total and length<=67108864 and entsize==0,'data_NOBITS_bounds')
        else:
            _need(offset<=total and length<=total-offset and (not length or offset>=64)
              and (alignment in (0,1) or offset%alignment==0),'data_section_span')
            if length:intervals.append((offset,offset+length))
        if kind==2:
            _need(entsize==24 and length>=24 and length%24==0 and 1<=row['info']<=length//24
              and row['link']>0 and sections[row['link']].get('type')==3,'data_symbol_table_shape')
        elif kind in (4,9):
            expected=24 if kind==4 else 16
            _need(entsize==expected and length%expected==0 and row['link']>0
              and sections[row['link']].get('type')==2 and 0<row['info']<shnum,'data_relocation_table_shape')
        else:
            _need(row['link']==row['info']==0,'data_non_table_indexes')
            _need((0<entsize<=67108864 and length%entsize==0) if row['flags']&0x10 else entsize==0,'data_entry_size')
        _need(not row['flags']&0x20 or row['flags']&0x10,'data_strings_merge')
        _need(not row['flags']&0x400 or kind in (1,8),'data_TLS_shape')
    intervals.sort();_need(all(a[1]<=b[0] for a,b in zip(intervals,intervals[1:])),'data_overlapping_sections_headers')
    table=b''.join(struct.pack('<IIQQQQIIQQ',*(row[key] for key in
      ('name_index','type','flags','address','offset','bytes','link','info','alignment','entry_bytes'))) for row in sections)
    _need(hashlib.sha256(table).hexdigest()==layout['section_table_sha256'],'data_section_table_content_hash')
    names=sections[shstrndx]
    _need(names['type']==3 and names['flags']==0 and 0<names['bytes']<=32768,'data_section_name_table')
    _need(all(row['name_index']<names['bytes'] for row in sections),'data_section_name_index')
    encoded_names=layout['section_name_table_hex']
    _need(isinstance(encoded_names,str) and len(encoded_names)==2*names['bytes']
      and re.fullmatch('[0-9a-f]+',encoded_names),'data_section_names_hex')
    strings=bytes.fromhex(encoded_names)
    _need(strings[:1]==strings[-1:]==b'\0' and hashlib.sha256(strings).hexdigest()==layout['section_name_table_sha256'],
      'data_section_names_content_hash')
    for row in sections:
        start=row['name_index'];end=strings.find(b'\0',start,min(len(strings),start+257))
        _need(end>=start and strings[start:end]==row['name'].encode('ascii'),'data_section_name_content_binding')


def _validate_data_certificates(profile,files,directories,euid):
    certificates=profile.get('relocatable_data_certificates')
    _need(isinstance(certificates,list) and len(certificates)<=1,'data_certificate_list')
    by_directory={row['source']:row for row in directories};seen=set()
    fields={'schema','source','kind','role','bytes','sha256','layout','whole_file_hash_complete',
      'identity_before','identity_opened','identity_fd_after','identity_name_after','identity_late',
      'parent_source','parent_identity_before','parent_identity_after','parent_identity_late','runtime_dependency_seed'}
    for certificate in certificates:
        _need(isinstance(certificate,dict) and set(certificate)==fields,'data_certificate_fields')
        source=certificate['source']
        _need(source==RELOCATABLE_DATA and source not in seen and source in files
          and files[source]['kind']==DATA_KIND,'data_certificate_literal_source')
        row=files[source];_identity(certificate,euid)
        _need(certificate['schema']=='ironleaf-nonloader-stdlib-data-certificate-v1'
          and certificate['kind']==DATA_KIND and certificate['role']=='nonloader_relocatable_data'
          and certificate['runtime_dependency_seed'] is False and certificate['whole_file_hash_complete'] is True,
          'data_certificate_role_fullhash')
        _need(certificate['bytes']==row['bytes'] and certificate['sha256']==row['sha256'],'data_certificate_file_hash')
        for key in ('identity_before','identity_opened','identity_fd_after','identity_name_after'):
            _need(certificate[key]==row[key],'data_certificate_identity_binding')
        late=certificate['identity_late']
        _need(isinstance(late,list) and len(late)==9 and all(type(x) is int for x in late),
          'data_certificate_late_identity_shape')
        _need(late==row['identity_before'],'data_certificate_late_identity')
        parent=source.rsplit('/',1)[0]
        _need(certificate['parent_source']==parent and parent in by_directory,'data_certificate_parent')
        parent_ids=[certificate[k] for k in ('parent_identity_before','parent_identity_after','parent_identity_late')]
        _need(all(isinstance(value,list) and len(value)==9 and all(type(x) is int for x in value) for value in parent_ids),
          'data_parent_identity_shape')
        before=parent_ids[0]
        _need(all(value==before for value in parent_ids) and stat.S_ISDIR(before[2]) and before[3]==0
          and stat.S_IMODE(before[2])&0o022==0,'data_parent_bookends_owner_mode')
        _need(before==by_directory[parent]['identity_before']==by_directory[parent]['identity_after']
          ==by_directory[parent]['identity_late'],'data_parent_inventory_binding')
        _data_layout(certificate['layout'],row['bytes'])
        seen.add(source)
    _need(seen=={path for path,row in files.items() if row['kind']==DATA_KIND},'data_certificate_complete_set')
    return certificates

def _validate_auxiliary_sources(profile,files):
    """One fixed package Python SOURCE; no code-safety or inert-data claim."""
    certificates=profile.get('auxiliary_python_source_certificates')
    _need(type(certificates) is list and len(certificates)<=1,'auxiliary_source_certificates')
    seen=set()
    fields={'schema','source','kind','role','bytes','sha256','whole_file_hash_complete',
      'identity_before','identity_opened','identity_fd_after','identity_name_after','identity_late',
      'ancestors','source_safety_attested','runtime_dependency_seed'}
    for certificate in certificates:
        _need(type(certificate) is dict and set(certificate)==fields,'auxiliary_source_certificate_fields')
        source=certificate['source'];row=files.get(source)
        _need(source==AUXILIARY_SOURCE and source not in seen and row is not None
          and row['kind']==AUXILIARY_KIND,'auxiliary_source_certificate_binding')
        _need(certificate['schema']=='ironleaf-fixed-python-source-certificate-v1'
          and certificate['kind']==AUXILIARY_KIND and certificate['role']=='python_source'
          and certificate['whole_file_hash_complete'] is True
          and certificate['source_safety_attested'] is False
          and certificate['runtime_dependency_seed'] is False,'auxiliary_source_certificate_role')
        _need(type(certificate['bytes']) is int and certificate['bytes']==row['bytes']
          and certificate['sha256']==row['sha256'],'auxiliary_source_certificate_size_hash')
        for key in ('identity_before','identity_opened','identity_fd_after','identity_name_after'):
            value=certificate[key]
            _need(type(value) is list and len(value)==9 and all(type(v) is int for v in value)
              and value==row[key],'auxiliary_source_file_bookends')
        late=certificate['identity_late']
        _need(type(late) is list and len(late)==9 and all(type(v) is int for v in late)
          and late==row['identity_before'],'auxiliary_source_late_identity')
        ancestors=certificate['ancestors']
        _need(type(ancestors) is list and len(ancestors)==3,'auxiliary_source_ancestors')
        for observed,expected in zip(ancestors,('/','/etc','/etc/python3.12')):
            _need(type(observed) is dict and set(observed)=={'path','identity_before','identity_opened',
              'identity_fd_after','identity_name_after','identity_late','identity_name_late'}
              and observed['path']==expected,'auxiliary_source_exact_ancestor')
            ids=[observed[key] for key in ('identity_before','identity_opened','identity_fd_after',
              'identity_name_after','identity_late','identity_name_late')]
            _need(all(type(value) is list and len(value)==9 and all(type(v) is int for v in value)
              for value in ids),'auxiliary_source_ancestor_identity_types')
            before=ids[0]
            _need(all(value==before for value in ids) and stat.S_ISDIR(before[2])
              and before[3]==0 and stat.S_IMODE(before[2])&0o022==0,'auxiliary_source_ancestor_custody')
        seen.add(source)
    _need(seen=={source for source,row in files.items() if row['kind']==AUXILIARY_KIND},
      'auxiliary_source_certificate_complete_set')
    return certificates


def _validate_declared_alias_bindings(profile,files):
    bindings=profile.get('declared_alias_bindings')
    _need(type(bindings) is list and len(bindings)<=2,'declared_alias_bindings')
    links={row['source']:row for row in profile['stdlib_links_metadata_only']}
    expected={}
    if LIBRARY_ALIAS in links:
        expected[LIBRARY_ALIAS]=(LIBRARY_LITERAL,'native_library',LIBROOT+'/'+LIBRARY_REQUESTED_BASENAME)
    if SOURCE_ALIAS in links:
        expected[SOURCE_ALIAS]=(AUXILIARY_SOURCE,'python_source',AUXILIARY_SOURCE)
    seen=set()
    for binding in bindings:
        _need(type(binding) is dict and set(binding)=={'source','literal_target','role','requested_path','provider','soname'},
          'declared_alias_binding_fields')
        source=binding['source'];_need(source in expected and source not in seen,'declared_alias_binding_source')
        target,role,requested=expected[source];link=links[source]
        _need(link['target']==target==binding['literal_target'] and binding['role']==role
          and binding['requested_path']==requested and link['identity_before'][3]==0,
          'declared_alias_literal_role_binding')
        provider=binding['provider'];row=files.get(provider)
        _need(row is not None and row['identity_before'][3]==0,'declared_alias_provider_root_owner')
        if role=='native_library':
            _need(_library(provider) and row['kind']=='os_library' and requested in row['destinations']
              and _soname(binding['soname']),
              'declared_alias_native_provider')
        else:
            _need(provider==AUXILIARY_SOURCE and row['kind']==AUXILIARY_KIND
              and row['destinations']==[AUXILIARY_SOURCE] and binding['soname'] is None,'declared_alias_python_source_provider')
        seen.add(source)
    _need(seen==set(expected),'declared_alias_binding_complete_set')
    _need((AUXILIARY_SOURCE in files)==(SOURCE_ALIAS in expected),'unrequested_auxiliary_source')
    return bindings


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
    _need(_same_data_policy(spec.get('nonloader_data_policy'),expected['nonloader_data_policy']),
      'spec_nonloader_data_policy_types_binding')
    _need(_same_data_policy(spec.get('amd64_plt_policy'),expected['amd64_plt_policy']),
      'spec_AMD64_PLT_policy_types_binding')
    _need(_same_data_policy(spec.get('declared_alias_dependency_policy'),expected['declared_alias_dependency_policy']),
      'spec_declared_alias_dependency_policy_types_binding')
    _need(spec==expected,'spec_changed')
    _need(isinstance(profile,dict) and len(_json(profile))+1<=MAX_REPORT,'profile_size')
    _need(profile.get('schema')==SCHEMA and profile.get('status')=='COLLECTED_DECLARED_ELF_CLOSURE','profile_status')
    _need(profile.get('spec_sha256')==spec_sha256(spec),'spec_binding')
    _need(profile.get('controller_sha256')==spec['controller_sha256'] and profile.get('required_imports')==spec['required_imports'],'controller_binding')
    _need(profile.get('elf_parser_sha256')==ELF_PARSER_SHA256,'ELF_parser_source_binding')
    _need(profile.get('native_seed_context')==spec['native_seed_context'],'native_seed_context_binding')
    _need(profile.get('python_executable')==PYTHON and profile.get('stdlib_root')==STDLIB and profile.get('os_library_root')==LIBROOT,'profile_roots')
    _need(profile.get('stdlib_scope')=='complete_bounded_tree','stdlib_scope')
    _need(_same_data_policy(profile.get('nonloader_data_policy'),spec['nonloader_data_policy']),
      'nonloader_data_policy_binding')
    _need(_same_data_policy(profile.get('amd64_plt_policy'),spec['amd64_plt_policy']),'AMD64_PLT_policy_binding')
    _need(_same_data_policy(profile.get('declared_alias_dependency_policy'),spec['declared_alias_dependency_policy']),
      'declared_alias_dependency_policy_binding')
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
        _need(source!=RELOCATABLE_DATA or kind==DATA_KIND,'literal_data_path_role_required')
        if kind==DATA_KIND:
            _need(source==RELOCATABLE_DATA and row['identity_before'][3]==0
              and row['identity_before'][2]&0o111==0,'literal_data_source_root_nonexec')
        if kind==AUXILIARY_KIND:
            _need(source==AUXILIARY_SOURCE and row['identity_before'][3]==0
              and 0<=row['bytes']<=MAX_AUXILIARY_SOURCE,'auxiliary_python_source_literal_owner_size')
        elif kind=='python_executable':_need(source==PYTHON,'Python_source')
        elif kind in STDLIB_KINDS:_need(source.startswith(STDLIB+'/'),'stdlib_source')
        elif kind=='elf_interpreter':_need(source==LOADER,'interpreter_source')
        else:_need(_library(source),'OS_library_source')
        destinations=row.get('destinations')
        _need(isinstance(destinations,list) and 0<len(destinations)<=64 and all(_path(v) for v in destinations) and len(set(destinations))==len(destinations),'destinations')
        if kind in ('python_executable',AUXILIARY_KIND) or kind in STDLIB_KINDS:_need(destinations==[source],'provider_destination')
        files[source]=row
    _need(PYTHON in files and files[PYTHON]['kind']=='python_executable','missing_python')
    _need(files[PYTHON]['identity_before'][2]&0o111!=0,'Python_not_executable')
    _need(any(row['source'].startswith(STDLIB+'/') for row in rows),'missing_stdlib')
    directories=profile.get('stdlib_directories');_need(isinstance(directories,list) and directories,'stdlib_directories')
    directory_paths=set()
    for directory in directories:
        _need(isinstance(directory,dict) and _path(directory.get('source')),'stdlib_directory_descriptor')
        path=directory['source'];_need(path!=RELOCATABLE_DATA,'data_path_not_directory')
        _need(path==STDLIB or path.startswith(STDLIB+'/'),'stdlib_directory_root')
        _need(path not in directory_paths and path not in files,'stdlib_directory_duplicate')
        ids=[directory.get(k) for k in ('identity_before','identity_after','identity_late')]
        _need(all(isinstance(v,list) and len(v)==9 and all(type(x) is int for x in v) for v in ids),'directory_identity_shape')
        _need(ids[0]==ids[1]==ids[2] and stat.S_ISDIR(ids[0][2]),'directory_bookends')
        _need(ids[0][3] in (0,c['effective_uid']) and stat.S_IMODE(ids[0][2])&0o022==0,'directory_owner_mode')
        directory_paths.add(path)
    _need(STDLIB in directory_paths,'stdlib_root_directory_missing')
    for row in rows:
        if row['kind'] in STDLIB_KINDS:_need(row['source'].rsplit('/',1)[0] in directory_paths,'stdlib_file_parent_missing')
    for path in directory_paths-{STDLIB}:_need(path.rsplit('/',1)[0] in directory_paths,'stdlib_directory_parent_missing')
    links=profile.get('stdlib_links_metadata_only');_need(isinstance(links,list),'stdlib_links')
    link_paths=set()
    for link in links:
        _need(isinstance(link,dict) and _path(link.get('source')) and link['source'].startswith(STDLIB+'/'),'stdlib_link_source')
        path=link['source'];_need(path!=RELOCATABLE_DATA,'data_path_not_link')
        _need(path not in link_paths and path not in files and path not in directory_paths,'stdlib_link_duplicate')
        _need(path.rsplit('/',1)[0] in directory_paths and link.get('metadata_only') is True,'stdlib_link_parent')
        target=link.get('target');_need(isinstance(target,str) and 0<len(target)<=512 and target.isascii(),'stdlib_link_target')
        before,after=link.get('identity_before'),link.get('identity_after')
        _need(link.get('identity_late')==before,'stdlib_link_late_identity')
        _need(isinstance(before,list) and len(before)==9 and all(type(v) is int for v in before) and before==after,'stdlib_link_identity')
        _need(stat.S_ISLNK(before[2]) and before[3] in (0,c['effective_uid']),'stdlib_link_owner_type')
        link_paths.add(path)
    auxiliary_certificates=_validate_auxiliary_sources(profile,files)
    alias_bindings=_validate_declared_alias_bindings(profile,files)
    counted={*files,*directory_paths,*link_paths}
    counted.update(row['path'] for cert in auxiliary_certificates for row in cert['ancestors'])
    _need(len(counted)<=c['entries'],'entry_ledger')
    _need(sum(row['bytes'] for row in rows)+tool['bytes']+mounts['before']['bytes']+mounts['after']['bytes']<=c['body_read_bytes'],'read_ledger')
    data_certificates=_validate_data_certificates(profile,files,directories,c['effective_uid'])
    objects=profile.get('elf_objects');_need(isinstance(objects,list) and 0<len(objects)
      and len(objects)+len(data_certificates)<=MAX_ELF_OBJECTS,'ELF_objects')
    elfs={};allowed_destinations={source:{source} for source in files};edges={};provider_for_name={}
    for elf in objects:
        _need(isinstance(elf,dict) and elf.get('source') in files,'ELF_source')
        source=elf['source'];_need(source not in elfs and files[source]['kind'] in ELF_KINDS,'ELF_duplicate_or_kind')
        _need(elf.get('elf_class')==64 and elf.get('machine')==62 and elf.get('byte_order')=='little' and elf.get('elf_type') in (2,3),'ELF_ABI')
        _need(elf.get('rpath') in (None,'') and elf.get('runpath') in (None,''),'dynamic_search_path')
        _need(elf.get('unsupported_dynamic_tags')==[],'unsupported_dynamic_edges')
        _need('amd64_plt' in elf,'AMD64_PLT_metadata_field_required')
        _validate_amd64_plt_metadata(elf['amd64_plt'],files[source]['bytes'])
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
    for binding in alias_bindings:
        if binding['role']!='native_library':continue
        provider=binding['provider'];requested=binding['requested_path'];soname=binding['soname']
        _need(provider in elfs and elfs[provider].get('soname')==soname,'declared_alias_library_SONAME')
        _need(provider_for_name.get(soname,provider)==provider,'declared_alias_library_provider_collision')
        provider_for_name[soname]=provider
        _need(requested in files[provider]['destinations'] and LIBROOT+'/'+soname in files[provider]['destinations'],
          'declared_alias_library_destination')
        seed_roots.append(provider);allowed_destinations[provider].update((requested,LIBROOT+'/'+soname))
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
      [dict(source='JRE_EXTERNAL_SEED',kind='JRE_SEED',soname=seed['soname'],provider=seed['provider']) for seed in profile['native_seed_bindings']]+
      [dict(source=binding['source'],kind='STDLIB_ALIAS_NATIVE',soname=binding['soname'],provider=binding['provider'])
        for binding in profile['declared_alias_bindings'] if binding['role']=='native_library'])


def _alias_failure(reason,source,link_source,link,predicate,parts,component):
    """Same ProfileError; bounded witness is created only after a failed guard."""
    error=ProfileError(reason)
    witness=dict(reason=reason,predicate=predicate,diagnostic_omitted='metadata_unavailable_or_out_of_bounds')
    try:
        target=link['target'];prefix='/'+'/'.join(parts)
        if not(_path(source) and _path(link_source) and type(link) is dict and link.get('source')==link_source
          and type(target) is str and 0<len(target)<=512 and target.isascii() and (prefix=='/' or _path(prefix))
          and (component is None or type(component) is str and len(component)<=512 and component.isascii())):
            raise ValueError('alias_witness_shape')
        identities={key:(list(link[key]) if type(link.get(key)) is list and len(link[key])==9
          and all(type(n) is int and -(1<<63)<=n<(1<<64) for n in link[key]) else None)
          for key in ('identity_before','identity_after','identity_late')}
        witness=dict(reason=reason,predicate=predicate,requested_alias_source=source,offending_link_source=link_source,
          literal_target_ascii_b64=base64.b64encode(target.encode('ascii')).decode('ascii'),literal_target_bytes=len(target),
          component_ascii_b64=None if component is None else base64.b64encode(component.encode('ascii')).decode('ascii'),
          resolved_prefix=prefix,link_identities=identities,
          omitted_fields=[] if all(v is not None for v in identities.values()) else ['one_or_more_link_identities_bound'])
        if len(_json(witness))>3000:
            for key in ('link_identities','resolved_prefix'):
                witness.pop(key,None);witness['omitted_fields'].append(key)
    except (LookupError,TypeError,ValueError,AttributeError,OverflowError,RecursionError):
        pass
    error._alias_witness=witness
    raise error


class _AliasDiagnosticLimit(Exception):pass


def _resolve_stdlib_alias(source,nodes,links,meter):
    """Resolve only the finite declared planned namespace; no prefix admission or I/O."""
    pending=source.lstrip('/').split('/');parts=[];hops=0;steps=0;origins=[source]*len(pending)
    while pending:
        if meter is not None:
            if meter[0]==0:raise _AliasDiagnosticLimit()
            meter[0]-=1
        steps+=1
        if not steps<=MAX_DEPTH*(MAX_DEPTH+1):
            origin=origins[0];_alias_failure('stdlib_alias_component_budget',source,origin,links[origin],'component_step_limit',parts,pending[0])
        part=pending.pop(0);origin=origins.pop(0)
        if part in ('','.'):continue
        if part=='..':
            if not parts:_alias_failure('stdlib_alias_escape',source,origin,links[origin],'relative_parent_outside_declared_namespace',parts,part)
            parts.pop();continue
        candidate='/'+'/'.join(parts+[part])
        if not candidate in nodes:
            outside=not(candidate==STDLIB or candidate.startswith(STDLIB+'/'))
            _alias_failure('stdlib_alias_escape' if outside else 'stdlib_alias_unresolved',source,origin,links[origin],
              'outside_declared_namespace' if outside else 'unresolved_component',parts,part)
        if nodes[candidate]=='link':
            hops+=1
            if not hops<=MAX_DEPTH:_alias_failure('stdlib_alias_hop_or_cycle',source,candidate,links[candidate],'hop_or_cycle_limit',parts,part)
            target=links[candidate]['target']
            if target.startswith('/'):
                if not(target==STDLIB or target.startswith(STDLIB+'/') or target in nodes):
                    _alias_failure('stdlib_alias_escape',source,candidate,links[candidate],'absolute_target_outside_declared_namespace',parts,None)
                parts=[];tail=target.lstrip('/')
            else:tail=target
            components=tail.split('/')
            if not len(components)<=MAX_DEPTH:
                _alias_failure('stdlib_alias_target_depth',source,candidate,links[candidate],'target_component_depth',parts,None)
            pending=components+pending;origins=[candidate]*len(components)+origins
        else:
            parts.append(part)
            if pending and not nodes[candidate]=='directory':
                _alias_failure('stdlib_alias_non_directory',source,origin,links[origin],'non_directory_component',parts,part)
    current='/'+'/'.join(parts)
    if not(current in nodes and nodes[current]!='link'):
        _alias_failure('stdlib_alias_unresolved',source,origin,links[origin],'unresolved_final',parts,None)
    if not(current==STDLIB or current.startswith(STDLIB+'/')) and nodes[current]!='file':
        _alias_failure('stdlib_alias_escape',source,origin,links[origin],'external_directory_not_a_file_binding',parts,None)
    return current


def _alias_failure_summary(profile,nodes,links,resolved,first_source,first_error):
    """Count each alias's first resolution refusal once, then raise first_error.

    Existing bounds: <=2048 aliases, each <=16 hops/272 component steps. Added
    diagnostic-only remaining-alias budget is8192 loop checks. Only
    cached declared nodes/targets are visited; no outside-root lookup occurs.
    Summary work never returns a mount plan, changes a guard, or resets a clock.
    """
    first_reason=str(first_error);counts={};predicates={};records=[];failed=0;passed=len(resolved);examined=len(resolved)
    complete=True;diagnostic_error=None;meter=[8192]
    def record(error):
        nonlocal failed,examined
        failed+=1;examined+=1;reason=str(error);counts[reason]=counts.get(reason,0)+1
        witness=getattr(error,'_alias_witness',dict(reason=reason,diagnostic_omitted='missing_witness'))
        predicate=witness.get('predicate','witness_unavailable');predicates[predicate]=predicates.get(predicate,0)+1
        if len(records)<16 and (not records or len(_json(records+[witness]))<=3000):records.append(witness)
    try:
        record(first_error)
        for source in links:
            if source in resolved or source==first_source:continue
            try:_resolve_stdlib_alias(source,nodes,links,meter)
            except ProfileError as error:record(error)
            else:passed+=1;examined+=1
    except _AliasDiagnosticLimit:
        complete=False;diagnostic_error='component_step_budget_exhausted'
    except (LookupError,TypeError,ValueError,AttributeError,OverflowError,RecursionError) as error:
        complete=False;diagnostic_error=type(error).__name__
    summary=dict(schema='ironleaf-stdlib-alias-failure-summary-v1',original_first_reason=first_reason,
      profile_manifest_sha256=profile.get('manifest_sha256') if _sha(profile.get('manifest_sha256')) else None,
      profile_spec_sha256=profile.get('spec_sha256') if _sha(profile.get('spec_sha256')) else None,
      elf_parser_sha256=profile.get('elf_parser_sha256') if _sha(profile.get('elf_parser_sha256')) else None,
      aliases_total=len(links),aliases_examined=examined,resolved_alias_count=passed,failed_alias_count=failed,
      failure_counts_by_reason=counts,failure_counts_by_predicate=predicates,records=records,
      omitted_count=failed-len(records),aliases_unexamined_count=len(links)-examined,
      resolution_analysis_complete=complete,failed_alias_count_is_lower_bound=not complete,
      details_complete=False,diagnostic_error=diagnostic_error,
      diagnostic_component_steps_used=8192-meter[0],diagnostic_component_step_limit=8192,
      global_membership_cycle_analysis='not_assessed_after_resolution_failure',all_future_failures_known=False,
      extra_IO_bytes=0,runtime_admitted=False)
    while len(_json(summary))>4000 and len(records)>1:
        records.pop();summary['omitted_count']=failed-len(records)
    if len(_json(summary))>4000 and records:
        for key in ('link_identities','resolved_prefix','component_ascii_b64'):
            if key in records[0]:records[0].pop(key);records[0].setdefault('omitted_fields',[]).append(key)
    summary['details_complete']=(complete and summary['omitted_count']==0
      and all(not row.get('omitted_fields') and 'diagnostic_omitted' not in row for row in records))
    raw=_json(summary)
    if len(raw)>4000:
        raw=_json(dict(schema='ironleaf-stdlib-alias-failure-summary-v1',diagnostic_omitted='summary_metadata_out_of_bounds',
          resolution_analysis_complete=False,all_future_failures_known=False))
    first_error.args=(first_reason+' '+raw.decode('ascii'),)
    raise first_error


def _closed_stdlib_aliases(profile):
    files={row['source']:row for row in profile['files']}
    dirs={row['source'] for row in profile['stdlib_directories']}
    links={row['source']:row for row in profile['stdlib_links_metadata_only']}
    nodes={p:'file' for p,row in files.items() if row['kind'] in STDLIB_KINDS}
    nodes.update({p:'directory' for p in dirs});nodes.update({p:'link' for p in links})
    # These are exact file bind destinations and necessary planned mountpoint parents,
    # never an assertion about external directory membership or a trusted directory root.
    for row in files.values():
        if row['kind'] in STDLIB_KINDS:continue
        for destination in row['destinations']:
            _need(destination not in nodes,'declared_namespace_file_collision')
            nodes[destination]='file'
    for path in tuple(nodes):
        parent=path.rsplit('/',1)[0] or '/'
        while True:
            _need(nodes.get(parent,'directory')=='directory','declared_namespace_parent_collision')
            nodes[parent]='directory'
            if parent=='/':break
            parent=parent.rsplit('/',1)[0] or '/'
    _need(len(nodes)<=MAX_ENTRIES,'declared_namespace_node_cap')
    resolved={}
    for source in links:
        try:resolved[source]=_resolve_stdlib_alias(source,nodes,links,None)
        except ProfileError as first_error:_alias_failure_summary(profile,nodes,links,resolved,source,first_error)
    # Directory membership plus aliases must be an acyclic closed graph.
    adjacency={p:[] for p in nodes}
    for p in nodes:
        if p!='/':adjacency[p.rsplit('/',1)[0] or '/'].append(p)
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
        if row['kind'] in STDLIB_KINDS:_need(row['identity_before'][3]==0,'stdlib_group_nonroot_file')
    for row in profile['stdlib_directories']:_need(row['identity_before'][3]==0,'stdlib_group_nonroot_directory')
    for row in profile['stdlib_links_metadata_only']:_need(row['identity_before'][3]==0,'stdlib_group_nonroot_link')
    root=next(row for row in profile['stdlib_directories'] if row['source']==STDLIB)
    mounts=[]
    for row in profile['files']:
        if row['kind'] in STDLIB_KINDS:continue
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
      stdlib_file_count=sum(row['kind'] in STDLIB_KINDS for row in profile['files']),
      stdlib_directory_count=len(profile['stdlib_directories']),closed_stdlib_aliases=aliases,
      host_mountinfo_relevant_sha256=profile['host_mountinfo']['after']['relevant_sha256'],
      new_regular_payload_copy_bytes=0,required_mountpoint_directories=sorted(directories),required_file_mountpoints=sorted(file_mountpoints),
      provider_mountpoint_node_count=len(directories)+len(file_mountpoints),
      caller_limits=dict(total_binds=256,total_argv_UTF8_bytes=262144,actual_mountinfo_bytes=65536,total_mountpoint_nodes=128),
      metadata_charge='Reserve/meter Docker image/config/writable-layer/mountpoint metadata in existing control pool; SizeRw0 does not prove zero metadata. No new payload copies or resource allowance.',
      verification='Caller must prove exact source/destination identities before+after binding, readonly and nonrecursive STDlib config, no nested mounts and same inventory view before Java. Trustedhostroot remains the same trust root as file binds; no hostile-root/write-lock attestation.',
      runtime_admitted=False,provenance_attested=False,reference_attempt_started=False)
