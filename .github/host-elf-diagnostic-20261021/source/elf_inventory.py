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
}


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
    always have unsupported_dynamic_tags=[]. Section contents, relocation targets,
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
        segment = {"offset": offset, "vaddr": vaddr, "filesz": filesz, "memsz": memsz}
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
              "unsupported_dynamic_tags": []}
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
