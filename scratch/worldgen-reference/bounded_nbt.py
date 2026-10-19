"""Original lossless, bounded offline NBT decoding from retained format facts.

Evidence: docs/NBT_CONTRACT.md, NBT_VIEWS.md and M4_PROTOCOL_RESEARCH.md.
This is a generic historical NBT contract, not a release-specific chunk schema.
Names/strings remain raw bytes; no guessed UTF-8 or modified-UTF-8 coercion.
"""
from dataclasses import dataclass
import struct


class DecodeRefused(ValueError):
    pass


def require(condition, message):
    if not condition:
        raise DecodeRefused(message)


@dataclass(frozen=True)
class NbtLimits:
    maximum_bytes: int = 8 * 1024 * 1024
    maximum_depth: int = 64
    maximum_tags: int = 65536
    maximum_collection_length: int = 262144
    maximum_string_bytes: int = 65535

    def validate(self):
        bounds = {'maximum_bytes': 8 * 1024 * 1024, 'maximum_depth': 64,
                  'maximum_tags': 65536, 'maximum_collection_length': 262144,
                  'maximum_string_bytes': 65535}
        for field, hard in bounds.items():
            value = getattr(self, field)
            require(type(value) is int and 0 <= value <= hard, 'invalid limit ' + field)
        require(self.maximum_depth > 0, 'invalid depth limit')


@dataclass(frozen=True)
class Tag:
    tag: int
    value: object


@dataclass(frozen=True)
class NamedTag:
    name: bytes
    value: Tag


@dataclass(frozen=True)
class ListPayload:
    element_tag: int
    items: tuple


class _Decoder:
    def __init__(self, raw, limits):
        require(type(raw) is bytes, 'immutable byte input required')
        require(isinstance(limits, NbtLimits), 'NBT limits required')
        limits.validate()
        require(len(raw) <= limits.maximum_bytes, 'NBT input byte bound')
        self.raw, self.limits, self.offset, self.tags = raw, limits, 0, 0

    def take(self, count):
        require(0 <= count <= len(self.raw) - self.offset, 'truncated NBT')
        result = self.raw[self.offset:self.offset + count]
        self.offset += count
        return result

    def unsigned_byte(self):
        return self.take(1)[0]

    def text(self):
        count = int.from_bytes(self.take(2), 'big')
        require(count <= self.limits.maximum_string_bytes, 'NBT string byte bound')
        return self.take(count)

    def count(self):
        count = int.from_bytes(self.take(4), 'big', signed=True)
        require(0 <= count <= self.limits.maximum_collection_length, 'NBT collection count bound')
        return count

    def payload(self, tag, depth):
        require(type(tag) is int and 1 <= tag <= 12, 'unknown NBT tag')
        require(depth <= self.limits.maximum_depth, 'NBT depth bound')
        self.tags += 1
        require(self.tags <= self.limits.maximum_tags, 'NBT tag bound')
        if tag in (1, 2, 3, 4):
            value = int.from_bytes(self.take(1 << (tag - 1)), 'big', signed=True)
        elif tag in (5, 6):
            # Keep all bit patterns, including NaN payloads and negative zero.
            value = int.from_bytes(self.take(4 if tag == 5 else 8), 'big')
        elif tag in (7, 11, 12):
            count = self.count()
            width = {7: 1, 11: 4, 12: 8}[tag]
            # Raw array bits retain width/byte order, with no per-element allocation.
            value = self.take(count * width)
        elif tag == 8:
            value = self.text()
        elif tag == 9:
            element = self.unsigned_byte()
            require(element <= 12, 'unknown list element tag')
            count = self.count()
            require(element != 0 or count == 0, 'nonempty End list')
            require(count <= self.limits.maximum_tags - self.tags, 'NBT list tag bound')
            value = ListPayload(element, tuple(self.payload(element, depth + 1) for _ in range(count)))
        else:
            children = []
            while True:
                child_tag = self.unsigned_byte()
                if child_tag == 0:
                    break
                require(1 <= child_tag <= 12, 'unknown compound child tag')
                require(len(children) < self.limits.maximum_collection_length, 'NBT compound child bound')
                require(depth + 1 <= self.limits.maximum_depth, 'NBT depth bound')
                require(self.tags < self.limits.maximum_tags, 'NBT tag bound')
                name = self.text()
                children.append(NamedTag(name, self.payload(child_tag, depth + 1)))
            value = tuple(children)
        return Tag(tag, value)


def decode_nbt(raw: bytes, limits=NbtLimits()) -> NamedTag:
    """Decode one exact named-file Compound root; refuse every trailing byte."""
    decoder = _Decoder(raw, limits)
    require(decoder.unsigned_byte() == 10, 'named file root must be Compound')
    name = decoder.text()
    value = decoder.payload(10, 1)
    require(decoder.offset == len(raw), 'trailing NBT bytes')
    return NamedTag(name, value)


def unique_field(compound: Tag, raw_name: bytes, expected_tag=None) -> Tag:
    """Semantic lookup refuses missing/duplicate raw names, never last-wins."""
    require(isinstance(compound, Tag) and compound.tag == 10, 'Compound required')
    require(type(raw_name) is bytes, 'raw field name required')
    matches = [entry.value for entry in compound.value if entry.name == raw_name]
    require(len(matches) == 1, 'missing or duplicate field ' + repr(raw_name))
    value = matches[0]
    require(expected_tag is None or value.tag == expected_tag, 'mistyped field ' + repr(raw_name))
    return value


def array_values(value: Tag):
    """Signed array iterator, preserving raw bit values in the immutable Tag."""
    require(isinstance(value, Tag) and value.tag in (7, 11, 12), 'array required')
    code = {7: '>b', 11: '>i', 12: '>q'}[value.tag]
    return (row[0] for row in struct.iter_unpack(code, value.value))


def typed_json(root: NamedTag):
    """Lossless JSON-ready tree; no floats, text coercion, key sorting or omission.

    Only decoder-produced immutable nodes are supported. JSON size is caller
    bounded separately; this retains every named field including unknown ones.
    """
    require(isinstance(root, NamedTag), 'NamedTag required')
    def convert(tag):
        if tag.tag in (5, 6):
            value = {'bits_hex': f'{tag.value:0{8 if tag.tag == 5 else 16}x}'}
        elif tag.tag in (7, 8, 11, 12):
            value = {'bytes_hex': tag.value.hex()}
        elif tag.tag == 9:
            value = {'element_tag': tag.value.element_tag,
                     'items': [convert(item) for item in tag.value.items]}
        elif tag.tag == 10:
            value = [{'name_hex': entry.name.hex(), 'value': convert(entry.value)}
                     for entry in tag.value]
        else:
            value = tag.value
        return {'tag': tag.tag, 'value': value}
    return {'schema': 'ironleaf-lossless-nbt-v1', 'name_hex': root.name.hex(),
            'value': convert(root.value)}
