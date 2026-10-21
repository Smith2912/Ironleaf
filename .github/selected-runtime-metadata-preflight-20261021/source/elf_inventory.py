"""Pure, bounded ELF inventory data parser; source proposal, not a loader.

Only caller-supplied bytes are inspected. No file, process, network, loader search,
or dlopen operation occurs here. A caller must separately hash-bind those bytes,
prove every retained $ORIGIN path stays in its runtime root, and qualify providers.
This result does not establish loader order or complete Java runtime closure.
"""
from __future__ import annotations

import re
import struct


MAX_ELF_BYTES = 64 * 1024 * 1024
MAX_PROGRAM_HEADERS = 128
MAX_DYNAMIC_ENTRIES = 2048
MAX_STRING_TABLE_BYTES = 256 * 1024
MAX_STRING_BYTES = 256
MAX_NEEDED = 64
MAX_READ_BYTES = 1024 * 1024
INTERPRETER = "/lib64/ld-linux-x86-64.so.2"

_HEADER = struct.Struct("<16sHHIQQQIHHHHHH")
_PROGRAM = struct.Struct("<IIQQQQQQ")
_DYNAMIC = struct.Struct("<qQ")
_ADDRESS_END = 1 << 64
_SAFE_NAME = re.compile(r"[A-Za-z0-9][A-Za-z0-9._+\-]*\Z")
_SAFE_COMPONENT = re.compile(r"[A-Za-z0-9._+\-]+\Z")

# Explicit subset: ordinary ELF program headers and current GNU metadata headers.
# Their payloads are not interpreted as instructions or dependency providers.
_PROGRAM_TYPES = {
    0, 1, 2, 3, 4, 6, 7,
    0x6474E550,  # GNU_EH_FRAME
    0x6474E551,  # GNU_STACK
    0x6474E552,  # GNU_RELRO
    0x6474E553,  # GNU_PROPERTY
}

# Known non-string standard/GNU fields are retained only as bounded table data
# while parsing. Unsupported tags (including audit/filter/provider semantics)
# refuse rather than silently widening this DT_NEEDED inventory contract.
_DYNAMIC_TAGS = {
    *range(0, 31),
    32, 33, 34, 35, 36, 37,  # PREINIT_ARRAY, SYMTAB_SHNDX, RELR family
    0x6FFFFEF5,  # GNU_HASH
    0x6FFFFEF6,  # TLSDESC_PLT
    0x6FFFFEF7,  # TLSDESC_GOT
    0x6FFFFFF0,  # VERSYM
    0x6FFFFFF9,  # RELACOUNT
    0x6FFFFFFA,  # RELCOUNT
    0x6FFFFFFB,  # FLAGS_1
    0x6FFFFFFC,  # VERDEF
    0x6FFFFFFD,  # VERDEFNUM
    0x6FFFFFFE,  # VERNEED
    0x6FFFFFFF,  # VERNEEDNUM
    0x70000000,  # AMD64 PLT address; exact optional structural tuple below.
    0x70000001,  # AMD64 PLT size in bytes.
    0x70000003,  # AMD64 PLT entry size in bytes. No processor-range wildcard.
}

_AMD64_PLT_TAGS = frozenset((0x70000000, 0x70000001, 0x70000003))


class ElfError(ValueError):
    """Malformed or unsupported inventory input; no partial result is admitted."""


def _require(condition, reason):
    if not condition:
        raise ElfError(reason)


def _span(offset, size, total, reason):
    _require(0 <= offset <= total and 0 <= size <= total - offset, reason)
    return offset, offset + size


def _virtual_end(address, size):
    _require(0 <= address < _ADDRESS_END and 0 <= size <= _ADDRESS_END - address,
             "virtual_address_overflow")
    return address + size


def _mapped_offset(address, size, loads):
    end = _virtual_end(address, size)
    candidates = []
    for segment in loads:
        if segment["vaddr"] <= address and end <= segment["vaddr"] + segment["filesz"]:
            candidates.append(segment["offset"] + address - segment["vaddr"])
    _require(len(candidates) == 1, "unmapped_or_ambiguous_virtual_span")
    return candidates[0]


def _read(read_at, total, offset, length):
    _require(type(offset) is int and type(length) is int and 0 <= length <= MAX_READ_BYTES,
             "ELF_read_window_bound")
    _span(offset, length, total, "ELF_read_window_outside_file")
    value = read_at(offset, length)
    _require(type(value) is bytes and len(value) == length, "short_or_nonbytes_ELF_read")
    return value


def validate_amd64_plt_metadata(value, size: int) -> None:
    """Validate reported structural metadata only, with no I/O or mutation.

    The finite all-or-none/positive/executable-mapping rules are conservative
    inventory policy. This does not validate PLT instructions, relocations,
    symbol versions, loader compatibility or whether rewriting is enabled.
    None explicitly means this parser observed none of the three tags.
    """
    _require(type(size) is int and 64 <= size <= MAX_ELF_BYTES, 'AMD64_PLT_file_size')
    if value is None:
        return
    fields = {'schema', 'role', 'dt_x86_64_plt', 'dt_x86_64_pltsz', 'dt_x86_64_pltent',
              'entry_count', 'mapped_file_offset', 'file_bytes', 'load_segments',
              'adds_provider_edges', 'instruction_relocation_validation', 'loader_compatibility_attested'}
    _require(type(value) is dict and set(value) == fields, 'AMD64_PLT_certificate_fields')
    _require(value['schema'] == 'ironleaf-amd64-plt-structural-metadata-v1'
             and value['role'] == 'processor_plt_structural_metadata'
             and value['adds_provider_edges'] is False
             and value['instruction_relocation_validation'] is False
             and value['loader_compatibility_attested'] is False, 'AMD64_PLT_certificate_scope')
    numbers = ('dt_x86_64_plt', 'dt_x86_64_pltsz', 'dt_x86_64_pltent',
               'entry_count', 'mapped_file_offset', 'file_bytes')
    _require(all(type(value[key]) is int and 0 <= value[key] < _ADDRESS_END for key in numbers),
             'AMD64_PLT_certificate_integer_fields')
    address, amount, entry = (value[key] for key in numbers[:3])
    _require(value['file_bytes'] == size and 0 < entry <= amount <= size
             and entry & (entry - 1) == 0 and address % entry == 0 and amount % entry == 0
             and value['entry_count'] == amount // entry, 'AMD64_PLT_tuple_shape')
    _virtual_end(address, amount)
    loads = value['load_segments']
    _require(type(loads) is list and 1 <= len(loads) <= MAX_PROGRAM_HEADERS, 'AMD64_PLT_LOAD_count')
    keys = {'index', 'offset', 'vaddr', 'filesz', 'memsz', 'permissions', 'alignment'}
    indexes = set()
    checked = []
    for segment in loads:
        _require(type(segment) is dict and set(segment) == keys
                 and all(type(segment[key]) is int and 0 <= segment[key] < _ADDRESS_END for key in keys),
                 'AMD64_PLT_LOAD_descriptor')
        _require(segment['index'] < MAX_PROGRAM_HEADERS and segment['index'] not in indexes,
                 'AMD64_PLT_LOAD_index')
        indexes.add(segment['index'])
        _require(segment['permissions'] & ~7 == 0 and segment['filesz'] <= segment['memsz'],
                 'AMD64_PLT_LOAD_flags_size')
        _span(segment['offset'], segment['filesz'], size, 'AMD64_PLT_LOAD_file_span')
        _virtual_end(segment['vaddr'], segment['memsz'])
        alignment = segment['alignment']
        _require(alignment in (0, 1) or alignment & (alignment - 1) == 0, 'AMD64_PLT_LOAD_alignment')
        _require(alignment in (0, 1) or segment['vaddr'] % alignment == segment['offset'] % alignment,
                 'AMD64_PLT_LOAD_alignment_disagreement')
        for previous in checked:
            _require(not (segment['memsz'] and previous['memsz']
                          and segment['vaddr'] < previous['vaddr'] + previous['memsz']
                          and previous['vaddr'] < segment['vaddr'] + segment['memsz']),
                     'AMD64_PLT_overlapping_LOAD_virtual_ranges')
        checked.append(segment)
    offset = _mapped_offset(address, amount, loads)
    selected = [segment for segment in loads
                if segment['vaddr'] <= address and address + amount <= segment['vaddr'] + segment['filesz']]
    _require(len(selected) == 1 and selected[0]['permissions'] & 1 != 0, 'AMD64_PLT_executable_LOAD_required')
    _require(offset == value['mapped_file_offset'], 'AMD64_PLT_file_mapping_binding')
    _span(offset, amount, size, 'AMD64_PLT_file_span')


def _amd64_plt_metadata(values, loads, size):
    present = _AMD64_PLT_TAGS.intersection(values)
    if not present:
        return None
    _require(present == _AMD64_PLT_TAGS, 'incomplete_AMD64_PLT_tuple')
    address, amount, entry = (values[tag] for tag in (0x70000000, 0x70000001, 0x70000003))
    # Check shape before division or mapping, without reading a PLT payload.
    _require(0 < entry <= amount <= size and entry & (entry - 1) == 0
             and address % entry == 0 and amount % entry == 0, 'AMD64_PLT_tuple_shape')
    value = dict(schema='ironleaf-amd64-plt-structural-metadata-v1', role='processor_plt_structural_metadata',
        dt_x86_64_plt=address, dt_x86_64_pltsz=amount, dt_x86_64_pltent=entry,
        entry_count=amount // entry, mapped_file_offset=_mapped_offset(address, amount, loads),
        file_bytes=size, load_segments=[dict(segment) for segment in loads], adds_provider_edges=False,
        instruction_relocation_validation=False, loader_compatibility_attested=False)
    validate_amd64_plt_metadata(value, size)
    return value


def _string(table, index):
    _require(0 <= index < len(table), "dynamic_string_offset_outside_table")
    stop = min(len(table), index + MAX_STRING_BYTES + 1)
    terminator = table.find(b"\0", index, stop)
    _require(terminator != -1, "unterminated_or_oversized_dynamic_string")
    try:
        return table[index:terminator].decode("ascii")
    except UnicodeDecodeError as error:
        raise ElfError("non_ascii_dynamic_string") from error


def _basename(value, label):
    _require(bool(_SAFE_NAME.fullmatch(value)), "unsafe_" + label + "_basename")
    return value


def _origin_paths(value, label):
    """Return unresolved DATA; this cannot certify caller-root containment."""
    _require(bool(value), "empty_" + label)
    result = value.split(":")
    for component in result:
        _require(bool(component), "empty_" + label + "_component")
        if component.startswith("${ORIGIN}"):
            suffix = component[len("${ORIGIN}"):]
        elif component.startswith("$ORIGIN"):
            suffix = component[len("$ORIGIN"):]
        else:
            raise ElfError("non_origin_" + label)
        _require(not suffix or suffix.startswith("/"), "unknown_origin_token_" + label)
        if suffix:
            # Dot segments remain explicit for the later inventory owner. An
            # escape cannot be decided without the origin and runtime root.
            _require(all(part and _SAFE_COMPONENT.fullmatch(part)
                         for part in suffix[1:].split("/")), "unsafe_" + label + "_component")
    _require(len(set(result)) == len(result), "duplicate_" + label + "_component")
    return result


def parse_elf(data: bytes) -> dict:
    """In-memory wrapper; bytes must already have caller-qualified provenance."""
    _require(type(data) is bytes, "bytes_input_required")
    return parse_elf_reader(lambda offset, length: data[offset:offset + length], len(data))


def parse_elf_reader(read_at, size: int) -> dict:
    """Inspect bounded metadata windows using a caller-owned qualified reader.

    read_at(offset, length) must return exactly that many bytes. Every callback is
    range-checked first and is <=1 MiB. Only header, program-header, interpreter,
    dynamic-table and string-table windows are requested. The caller owns file
    custody, hashes/bookends, deadlines and charging every read to its ledger;
    callback exceptions propagate unchanged. There is no filesystem I/O here.

    System V or Linux OSABI with ABI version zero is accepted. Results contain
    numeric elf_class/machine/elf_type, little byte_order, nullable interp/soname,
    ordered unique needed and unresolved rpath/runpath lists. Accepted results
    always have unsupported_dynamic_tags=[] and explicit amd64_plt=None or a
    finite structural certificate for the exact three AMD64 PLT tags. This
    metadata can affect the loader; it does not attest compatibility or rewriting.
    Section contents, relocation targets,
    symbols and runtime behavior are outside this inventory's scope.
    """
    _require(callable(read_at), "ELF_reader_required")
    _require(type(size) is int and _HEADER.size <= size <= MAX_ELF_BYTES, "ELF_byte_bound")
    (ident, elf_type, machine, version, _entry, phoff, shoff, flags, ehsize,
     phentsize, phnum, shentsize, shnum, shstrndx) = _HEADER.unpack(_read(read_at, size, 0, _HEADER.size))
    _require(ident[:4] == b"\x7fELF", "ELF_magic")
    _require(ident[4] == 2, "unsupported_ELF_class")
    _require(ident[5] == 1, "unsupported_ELF_byte_order")
    _require(ident[6] == 1 and version == 1, "unsupported_ELF_version")
    _require(ident[7] in (0, 3) and ident[8] == 0 and not any(ident[9:]),
             "unsupported_ELF_ABI")
    _require(elf_type in (2, 3) and machine == 62 and flags == 0,
             "unsupported_ELF_type_machine_or_flags")
    _require(ehsize == _HEADER.size and phentsize == _PROGRAM.size
             and 1 <= phnum <= MAX_PROGRAM_HEADERS and phoff >= _HEADER.size,
             "program_header_shape_or_bound")
    _span(phoff, phnum * phentsize, size, "truncated_program_headers")
    if shnum:
        _require(shentsize == 64 and shoff >= _HEADER.size and shstrndx < shnum,
                 "unsupported_section_header_shape")
        _span(shoff, shnum * shentsize, size, "truncated_section_headers")
    else:
        _require(shoff == 0 and shstrndx == 0 and shentsize in (0, 64),
                 "unsupported_extended_section_headers")

    loads = []
    dynamic = None
    interpreter = None
    programs = _read(read_at, size, phoff, phnum * phentsize)
    for index in range(phnum):
        (kind, permissions, offset, vaddr, _paddr, filesz, memsz,
         alignment) = _PROGRAM.unpack_from(programs, index * phentsize)
        _require(kind in _PROGRAM_TYPES, f"unsupported_program_type_{kind:#x}")
        _require(permissions & ~7 == 0, "unsupported_program_flags")
        _span(offset, filesz, size, "truncated_program_payload")
        _virtual_end(vaddr, memsz)
        _require(alignment in (0, 1) or alignment & (alignment - 1) == 0,
                 "invalid_program_alignment")
        segment = {"offset": offset, "vaddr": vaddr, "filesz": filesz, "memsz": memsz,
                   "index": index, "permissions": permissions, "alignment": alignment}
        if kind == 1:
            _require(filesz <= memsz, "LOAD_file_exceeds_memory")
            _require(alignment in (0, 1) or vaddr % alignment == offset % alignment,
                     "LOAD_alignment_disagreement")
            for previous in loads:
                _require(not (memsz and previous["memsz"]
                              and vaddr < previous["vaddr"] + previous["memsz"]
                              and previous["vaddr"] < vaddr + memsz),
                         "overlapping_LOAD_virtual_ranges")
            loads.append(segment)
        elif kind == 2:
            _require(dynamic is None, "duplicate_DYNAMIC_segment")
            _require(filesz <= memsz, "DYNAMIC_file_exceeds_memory")
            _require(filesz > 0 and filesz % _DYNAMIC.size == 0
                     and filesz // _DYNAMIC.size <= MAX_DYNAMIC_ENTRIES,
                     "dynamic_table_shape_or_bound")
            dynamic = segment
        elif kind == 3:
            _require(interpreter is None, "duplicate_INTERP_segment")
            expected = INTERPRETER.encode("ascii") + b"\0"
            _require(filesz == len(expected), "unsupported_or_unterminated_interpreter")
            _require(_read(read_at, size, offset, filesz) == expected,
                     "unsupported_or_unterminated_interpreter")
            interpreter = INTERPRETER
    _require(bool(loads), "LOAD_segment_required")

    result = {"elf_class": 64, "machine": 62, "byte_order": "little", "elf_type": elf_type,
              "interp": interpreter, "soname": None, "needed": [], "rpath": [], "runpath": [],
              "unsupported_dynamic_tags": [], "amd64_plt": None}
    if dynamic is None:
        return result
    _require(_mapped_offset(dynamic["vaddr"], dynamic["filesz"], loads) == dynamic["offset"],
             "dynamic_file_virtual_mapping_disagreement")

    values = {}
    needed_offsets = []
    terminated = False
    dynamic_data = _read(read_at, size, dynamic["offset"], dynamic["filesz"])
    for index in range(dynamic["filesz"] // _DYNAMIC.size):
        tag, value = _DYNAMIC.unpack_from(dynamic_data, index * _DYNAMIC.size)
        if terminated:
            _require(tag == 0 and value == 0, "nonzero_dynamic_data_after_NULL")
            continue
        _require(tag in _DYNAMIC_TAGS, f"unsupported_dynamic_tag_{tag:#x}")
        if tag == 0:
            _require(value == 0, "nonzero_dynamic_NULL_value")
            terminated = True
        elif tag == 1:
            _require(len(needed_offsets) < MAX_NEEDED, "NEEDED_count_bound")
            needed_offsets.append(value)
        else:
            _require(tag not in values, f"duplicate_dynamic_tag_{tag:#x}")
            values[tag] = value
    _require(terminated, "unterminated_dynamic_table")
    result['amd64_plt'] = _amd64_plt_metadata(values, loads, size)

    string_tags = (14, 15, 29)
    has_strings = bool(needed_offsets) or any(tag in values for tag in string_tags)
    has_table = 5 in values or 10 in values
    _require(not has_table or (5 in values and 10 in values), "incomplete_dynamic_string_table")
    _require(not has_strings or has_table, "missing_dynamic_string_table")
    if not has_table:
        return result
    table_size = values[10]
    _require(1 <= table_size <= MAX_STRING_TABLE_BYTES, "dynamic_string_table_bound")
    table_offset = _mapped_offset(values[5], table_size, loads)
    table = _read(read_at, size, table_offset, table_size)
    _require(table[0] == 0 and table[-1] == 0, "dynamic_string_table_boundary_NUL")
    for offset in needed_offsets:
        name = _basename(_string(table, offset), "NEEDED")
        _require(name not in result["needed"], "duplicate_NEEDED_name")
        result["needed"].append(name)
    if 14 in values:
        result["soname"] = _basename(_string(table, values[14]), "SONAME")
    if 15 in values:
        result["rpath"] = _origin_paths(_string(table, values[15]), "RPATH")
    if 29 in values:
        result["runpath"] = _origin_paths(_string(table, values[29]), "RUNPATH")
    return result


# Additive DATA API preserved from b634. The runtime reader above has only the
# separately reviewed finite AMD64 PLT metadata delta. DATA policy is unchanged.
import hashlib as _data_hashlib

_DATA_SECTION = struct.Struct('<IIQQQQIIQQ')
MAX_DATA_SECTIONS = 128
MAX_DATA_NAME_BYTES = 32768
_DATA_SECTION_TYPES = frozenset((1, 2, 3, 4, 7, 8, 9))
_DATA_SECTION_FLAGS = 1 | 2 | 4 | 0x10 | 0x20 | 0x40 | 0x400


def parse_relocatable_data_reader(read_at, size: int) -> dict:
    """Bounded ELF64LE ET_REL section-layout certificate, never loader input.

    The caller alone permits the one literal data path, proves non-executable
    root ownership and hashes the full file with its original FD bookends.
    This checks header/section-table layout, names, ranges and table indexes;
    symbol values and relocation instructions are not interpreted or executed.
    Runtime parse_elf_reader remains strict and still refuses ET_REL.
    """
    _require(callable(read_at) and type(size) is int and _HEADER.size <= size <= MAX_ELF_BYTES,
             'relocatable_data_reader_or_size')
    header = _read(read_at, size, 0, _HEADER.size)
    (ident, elf_type, machine, version, entry, phoff, shoff, flags, ehsize,
     phentsize, phnum, shentsize, shnum, shstrndx) = _HEADER.unpack(header)
    _require(ident[:7] == b'\x7fELF\x02\x01\x01' and version == 1
             and ident[7] in (0, 3) and ident[8] == 0 and not any(ident[9:]),
             'relocatable_data_ident_ABI')
    _require(elf_type == 1 and machine == 62 and flags == 0 and entry == 0,
             'relocatable_data_type_machine_flags_entry')
    _require(ehsize == 64 and phoff == phentsize == phnum == 0,
             'relocatable_data_no_program_headers')
    _require(shentsize == _DATA_SECTION.size and 2 <= shnum <= MAX_DATA_SECTIONS
             and 0 < shstrndx < shnum and shoff >= 64 and shoff % 8 == 0,
             'relocatable_data_section_header_shape_no_extended_indexes')
    _span(shoff, shnum * shentsize, size, 'relocatable_data_section_table_bounds')
    table = _read(read_at, size, shoff, shnum * shentsize)
    sections = [_DATA_SECTION.unpack_from(table, i * shentsize) for i in range(shnum)]
    _require(all(value == 0 for value in sections[0]), 'relocatable_data_section0_no_extensions')
    intervals = [(0, 64), (shoff, shoff + len(table))]
    for index, section in enumerate(sections[1:], 1):
        name, kind, section_flags, address, offset, length, link, info, alignment, entsize = section
        _require(kind in _DATA_SECTION_TYPES and section_flags & ~_DATA_SECTION_FLAGS == 0,
                 'relocatable_data_section_type_or_flags')
        _require(address == 0 and alignment <= MAX_ELF_BYTES
                 and (alignment in (0, 1) or alignment & (alignment - 1) == 0),
                 'relocatable_data_section_address_alignment')
        _require(link < shnum and (not section_flags & 0x40 or info < shnum),
                 'relocatable_data_section_link_index')
        if kind == 8:  # NOBITS occupies no file bytes; do not invent a payload.
            _require(offset <= size and length <= MAX_ELF_BYTES and entsize == 0,
                     'relocatable_data_NOBITS_bounds')
        else:
            _span(offset, length, size, 'relocatable_data_section_payload_bounds')
            _require(not length or offset >= 64, 'relocatable_data_section_overlaps_header')
            _require(alignment in (0, 1) or offset % alignment == 0,
                     'relocatable_data_section_file_alignment')
            if length: intervals.append((offset, offset + length))
        if kind == 2:
            _require(entsize == 24 and length >= 24 and length % 24 == 0
                     and 1 <= info <= length // 24 and 0 < link < shnum
                     and sections[link][1] == 3, 'relocatable_data_symbol_table_shape')
        elif kind in (4, 9):
            expected_size = 24 if kind == 4 else 16
            _require(entsize == expected_size and length % expected_size == 0
                     and 0 < link < shnum and sections[link][1] == 2
                     and 0 < info < shnum, 'relocatable_data_relocation_table_shape')
        else:
            _require(link == 0 and info == 0, 'relocatable_data_non_table_indexes')
            if section_flags & 0x10:
                _require(0 < entsize <= MAX_ELF_BYTES and length % entsize == 0,
                         'relocatable_data_merge_entry_shape')
            else:
                _require(entsize == 0, 'relocatable_data_unexpected_entry_size')
        _require(not section_flags & 0x20 or section_flags & 0x10,
                 'relocatable_data_strings_without_merge')
        _require(not section_flags & 0x400 or kind in (1, 8), 'relocatable_data_TLS_shape')
    intervals.sort()
    _require(all(a[1] <= b[0] for a, b in zip(intervals, intervals[1:])),
             'relocatable_data_overlapping_sections_or_headers')
    names = sections[shstrndx]
    _require(names[1] == 3 and names[2] == 0 and 0 < names[5] <= MAX_DATA_NAME_BYTES,
             'relocatable_data_section_names_shape')
    strings = _read(read_at, size, names[4], names[5])
    _require(strings[:1] == strings[-1:] == b'\0', 'relocatable_data_section_names_terminated')
    rows = []
    keys = ('name_index', 'type', 'flags', 'address', 'offset', 'bytes', 'link', 'info', 'alignment', 'entry_bytes')
    for index, values in enumerate(sections):
        start = values[0]
        _require(start < len(strings), 'relocatable_data_section_name_index')
        end = strings.find(b'\0', start, min(len(strings), start + MAX_STRING_BYTES + 1))
        _require(end >= start, 'relocatable_data_section_name_bound')
        try:
            name = strings[start:end].decode('ascii')
        except UnicodeDecodeError as error:
            raise ElfError('relocatable_data_non_ASCII_section_name') from error
        _require(not name or re.fullmatch(r'[A-Za-z0-9._+\-]+', name), 'relocatable_data_section_name_encoding')
        rows.append(dict(index=index, name=name, **dict(zip(keys, values))))
    return dict(schema='ironleaf-nonloader-relocatable-layout-v1', role='nonloader_relocatable_data',
        elf_class=64, byte_order='little', elf_type=elf_type, machine=machine, e_flags=flags, e_entry=entry,
        header_hex=header.hex(), header_prefix_sha256=_data_hashlib.sha256(header).hexdigest(),
        program_header_offset=phoff, program_header_entry_bytes=phentsize, program_header_count=phnum,
        section_header_offset=shoff, section_header_entry_bytes=shentsize, section_count=shnum,
        section_name_index=shstrndx, section_table_sha256=_data_hashlib.sha256(table).hexdigest(),
        section_name_table_sha256=_data_hashlib.sha256(strings).hexdigest(), section_name_table_hex=strings.hex(), sections=rows,
        runtime_dependency_seed=False)
