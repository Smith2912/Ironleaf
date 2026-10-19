#!/usr/bin/env python3
"""Original bounded offline NBT capture; input compression is always explicit.

This does not read region framing, infer a saved-chunk schema, run a game,
authenticate provenance or produce an admitted worldgen comparison fixture.
"""
import argparse
from dataclasses import asdict, dataclass
import hashlib
import json
from pathlib import Path
import stat
import sys
import zlib

sys.dont_write_bytecode = True
from bounded_nbt import DecodeRefused, NbtLimits, decode_nbt, require, typed_json


@dataclass(frozen=True)
class CaptureLimits:
    maximum_input_bytes: int = 8 * 1024 * 1024
    maximum_output_bytes: int = 16 * 1024 * 1024
    nbt: NbtLimits = NbtLimits()

    def validate(self):
        require(type(self.maximum_input_bytes) is int and
                0 <= self.maximum_input_bytes <= 8 * 1024 * 1024, 'input limit')
        require(type(self.maximum_output_bytes) is int and
                0 <= self.maximum_output_bytes <= 16 * 1024 * 1024, 'output limit')
        require(isinstance(self.nbt, NbtLimits), 'NBT limits required')
        self.nbt.validate()


def decompress_nbt(raw: bytes, mode: str, limits=CaptureLimits()) -> bytes:
    """One complete raw/gzip/zlib stream only; never auto-detect or concatenate."""
    limits.validate()
    require(type(raw) is bytes and len(raw) <= limits.maximum_input_bytes, 'compressed/input byte bound')
    require(mode in ('raw', 'gzip', 'zlib'), 'explicit raw/gzip/zlib mode required')
    cap = limits.nbt.maximum_bytes
    if mode == 'raw':
        require(len(raw) <= cap, 'raw NBT byte bound')
        return raw
    inflater = zlib.decompressobj(31 if mode == 'gzip' else 15)
    try:
        decoded = inflater.decompress(raw, cap + 1)
    except zlib.error as error:
        raise DecodeRefused('invalid compressed stream/checksum') from error
    require(len(decoded) <= cap, 'decompressed NBT byte bound')
    require(inflater.eof, 'truncated compressed stream or dictionary required')
    require(not inflater.unconsumed_tail, 'unconsumed compressed bytes')
    require(not inflater.unused_data, 'trailing/concatenated compressed streams')
    # eof plus empty tails proves the complete stream was consumed. No unbounded
    # flush or second member is admitted after this bounded decompression call.
    return decoded


def capture_bytes(raw: bytes, mode: str, source_path: str,
                  limits=CaptureLimits()) -> dict:
    """Return lossless typed capture data, not a release-semantic chunk record."""
    require(type(source_path) is str and 0 < len(source_path) <= 4096, 'explicit source path')
    decoded = decompress_nbt(raw, mode, limits)
    root = decode_nbt(decoded, limits.nbt)
    return {'schema': 'ironleaf-offline-nbt-capture-v1', 'input_mode': mode,
            'source': {'path': source_path, 'bytes': len(raw),
                       'sha256': hashlib.sha256(raw).hexdigest()},
            'decompressed': {'bytes': len(decoded), 'sha256': hashlib.sha256(decoded).hexdigest()},
            'limits': asdict(limits), 'nbt': typed_json(root),
            'qualification': {'release_schema_verified': False,
                              'generation_stage_verified': False,
                              'settings_or_registry_verified': False,
                              'fixture_admitted': False}}


def encode_capture(capture, maximum_output_bytes=16 * 1024 * 1024):
    require(type(maximum_output_bytes) is int and
            0 <= maximum_output_bytes <= 16 * 1024 * 1024, 'JSON output limit')
    output = bytearray()
    encoder = json.JSONEncoder(sort_keys=True, separators=(',', ':'), ensure_ascii=True,
                               allow_nan=False)
    try:
        for chunk in encoder.iterencode(capture):
            raw = chunk.encode('ascii')
            require(len(output) + len(raw) + 1 <= maximum_output_bytes, 'JSON output byte bound')
            output.extend(raw)
    except (ValueError, TypeError, RecursionError) as error:
        raise DecodeRefused('unsupported/deep capture representation') from error
    output.append(10)
    return bytes(output)


def read_bounded(path, maximum):
    with Path(path).open('rb') as stream:
        raw = stream.read(maximum + 1)
    require(len(raw) <= maximum, 'file byte bound')
    return raw


def regular_path(path):
    resolved = Path(path).resolve(strict=True)
    require(stat.S_ISREG(resolved.stat().st_mode), 'regular offline file required')
    return resolved


def write_exclusive(path, encoded):
    """Never replace any existing path, including input or failed prior output.

    A filesystem write failure may leave an exclusive partial file. It is kept
    for inspection, never retried/replaced or reported as a successful capture.
    """
    with Path(path).open('xb') as stream:
        written = stream.write(encoded)
        require(written == len(encoded), 'partial capture write')


def load_capture(path, limits=CaptureLimits()):
    limits.validate()
    def unique(pairs):
        value = {}
        for key, item in pairs:
            require(key not in value, 'duplicate capture JSON key')
            value[key] = item
        return value
    def invalid(_):
        raise DecodeRefused('floating/nonfinite capture scalar')
    try:
        return json.loads(read_bounded(path, limits.maximum_output_bytes),
                          object_pairs_hook=unique, parse_float=invalid, parse_constant=invalid)
    except (ValueError, UnicodeError, RecursionError) as error:
        raise DecodeRefused('invalid capture JSON') from error


def verify_capture(capture, raw, mode, source_path, limits=CaptureLimits()):
    """Recompute all bytes/hashes/types using caller-pinned mode/path/limits.

    Equality validates this source capture only. It proves neither game origin
    nor a particular seed/settings/dimension/generation freeze boundary.
    """
    expected = capture_bytes(raw, mode, source_path, limits)
    # Canonical JSON distinguishes bool/int, widths, raw names, ordering and
    # unknown fields. A self-reported hash alone never supplies this verification.
    require(encode_capture(capture, limits.maximum_output_bytes) ==
            encode_capture(expected, limits.maximum_output_bytes), 'capture/source mismatch')
    return {'capture_verified': True, 'release_schema_verified': False,
            'fixture_admitted': False}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('operation', choices=('capture', 'verify'))
    parser.add_argument('input', type=Path)
    parser.add_argument('output_or_capture', type=Path)
    parser.add_argument('--mode', required=True, choices=('raw', 'gzip', 'zlib'))
    args = parser.parse_args()
    limits = CaptureLimits()
    try:
        input_path = regular_path(args.input)
        source = str(input_path)
        raw = read_bounded(input_path, limits.maximum_input_bytes)
        if args.operation == 'capture':
            value = capture_bytes(raw, args.mode, source, limits)
            encoded = encode_capture(value, limits.maximum_output_bytes)
            write_exclusive(args.output_or_capture, encoded)
            result = {'capture_written': True, 'output_bytes': len(encoded),
                      'output_sha256': hashlib.sha256(encoded).hexdigest(),
                      'fixture_admitted': False}
        else:
            value = load_capture(regular_path(args.output_or_capture), limits)
            result = verify_capture(value, raw, args.mode, source, limits)
        print(json.dumps(result, sort_keys=True))
    except (DecodeRefused, OSError, ValueError, TypeError, OverflowError) as error:
        print(json.dumps({'refused': str(error)}))
        return 2
    return 0


if __name__ == '__main__':
    sys.exit(main())
