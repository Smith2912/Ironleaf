# Read-only static ELF/source audit. Never loads/executes a fixture/library.
import ast,hashlib,json,pathlib,re,struct,subprocess
ROOT=pathlib.Path(__file__).resolve().parent
def run(args,cap=16000000):
 p=subprocess.run(args,capture_output=True,text=True,timeout=15)
 assert p.returncode==0,p.stderr;assert len(p.stdout)<=cap
 return p.stdout
def digest(p):return hashlib.sha256(p.read_bytes()).hexdigest()
paths=[ROOT/'qualified-worker',ROOT/'qualified-ignored-receiver',ROOT/'cfb8.so',pathlib.Path('/workspace/tooling/openssl-3.5.9/lib/libcrypto.so.3')]+sorted((ROOT/'image-loader-inputs').iterdir())
records=[]
for p in paths:
 dynamic=run(['readelf','-d',str(p)]);headers=run(['readelf','-SW',str(p)]);relocations=run(['readelf','-rW',str(p)])
 dynsymbols=run(['nm','-D','-an',str(p)])
 symbols=run(['nm','-an',str(p)]) if p.name in ('qualified-worker','qualified-ignored-receiver','cfb8.so','libcrypto.so.3') else dynsymbols
 names={int(line.split()[0],16):line.split()[2] for line in symbols.splitlines() if len(line.split())==3 and re.fullmatch('[0-9a-f]+',line.split()[0])}
 relative={}
 for line in relocations.splitlines():
  fields=line.split()
  if len(fields)>=4 and fields[2]=='R_X86_64_RELATIVE':relative[int(fields[0],16)]=int(fields[-1],16)
  elif len(fields)>=7 and fields[2]=='R_X86_64_64':
   addend=int(fields[-1],16)*(1 if fields[-2]=='+' else -1);relative[int(fields[0],16)]=int(fields[3],16)+addend
 initializers=[]
 for section in ('.preinit_array','.init_array','.fini_array'):
  m=re.search(re.escape(section)+r'\s+(?:PREINIT_ARRAY|INIT_ARRAY|FINI_ARRAY)\s+([0-9a-f]+)\s+([0-9a-f]+)\s+([0-9a-f]+)',headers)
  if not m:continue
  virtual,offset,size=(int(v,16) for v in m.groups());raw=p.read_bytes()[offset:offset+size];assert len(raw)==size and size%8==0
  for i,address in enumerate(struct.unpack('<'+'Q'*(size//8),raw)):
   target=relative.get(virtual+8*i,address);assert target!=0,'unresolved constructor placeholder'
   initializers.append({'section':section,'slot_address':hex(virtual+8*i),'raw_slot':hex(address),'relocation_resolved_address':hex(target),'symbol':names.get(target,'stripped/local; address disassembly'),'resolved_from_relocation':virtual+8*i in relative})
 for tag in ('INIT','FINI'):
  m=re.search(r'\('+tag+r'\)\s+(0x[0-9a-f]+)',dynamic)
  if m:initializers.append({'section':'DT_'+tag,'relocation_resolved_address':m.group(1),'symbol':names.get(int(m.group(1),16),'dynamic entrypoint')})
 text=dynamic+'\n'+headers+'\n'+relocations+'\n'
 for entry in initializers:
  address=int(entry['relocation_resolved_address'],16);text+=run(['objdump','-d','--start-address='+str(address),'--stop-address='+str(address+160),str(p)])
 if p.name in ('qualified-worker','qualified-ignored-receiver'):
  for name in ('do_library_init','aws_lc_0_45_0_OPENSSL_cpuid_setup','OPENSSL_cpuid','os_supports_avx512','aws_lc_0_45_0_handle_cpu_env'):text+=run(['objdump','-d','--disassemble='+name,str(p)])
 if p.name=='libcrypto.so.3':
  for name in ('OPENSSL_cpuid_setup','OPENSSL_ia32_cpuid'):text+=run(['objdump','-d','--disassemble='+name,str(p)])
 out=ROOT/(p.name+'-startup-static.txt');out.write_text(text)
 imports=[line.split()[-1] for line in dynsymbols.splitlines() if ' U ' in ' '+line+' ']
 records.append({'file':str(p),'sha256':digest(p),'bytes':p.stat().st_size,'needed':re.findall(r'NEEDED.*\[(.*?)\]',dynamic),'runpath':re.findall(r'RUNPATH.*\[(.*?)\]',dynamic),'bind_now':'BIND_NOW' in dynamic or ' NOW' in dynamic,'initializers_and_finalizers':initializers,'dynamic_imports':imports,'disassembly':str(out),'runtime_executed':False})
crypto=paths[3];exports={line.split()[-1].split('@')[0] for line in run(['nm','-D','--defined-only',str(crypto)]).splitlines() if line.split()}
for record,p in zip(records,paths):
 if p.name not in ('qualified-worker','qualified-ignored-receiver'):continue
 symbols=run(['nm','-g','--defined-only',str(p)]);defined={line.split()[-1] for line in symbols.splitlines() if line.split()}
 assert not (defined&exports),'native interposition collision'
 record['crypto_export_interposition_collisions']=[];record['aws_lc_prefixed_definitions']=sum(name.startswith('aws_lc_0_45_0_') for name in defined)
 record['versioned_manual_crypto_imports']=[name for name in record['dynamic_imports'] if name.split('@')[0] in exports]
 assert record['runpath']==['/workspace/tooling/openssl-3.5.9/lib'] and record['bind_now']
for p in ROOT.glob('*.py'):ast.parse(p.read_text(),filename=str(p))
(ROOT/'constructor-audit.json').write_text(json.dumps({'pin':'ca8bf7e104d3ac2af38bdfab8d175b564d225f44','objects':records,'runtime_executed':False,'relocations_resolved':True,'startup_scope':'CPU capability constructors precede main: AWS-LC do_library_init -> prefixed cpuid_setup; qualified libcrypto DT_INIT -> cpuid_setup. No config/provider/RNG init seen in those entrypoints. libc/loader transitive behavior is not universally proven by entrypoint disassembly. Worker environment excludes CPU/loader overrides.','first_call_observation':'public worker explicit native-before/after ACK mappings; ignored original entry only first-observed-after-exec mapping, not guaranteed before NativeLogin'},indent=2)+'\n')
print(json.dumps({'static_objects':len(records),'relocation_resolved_audit':True,'python_AST':'passed','native_interposition_collisions':0,'runtime_executed':False}))
