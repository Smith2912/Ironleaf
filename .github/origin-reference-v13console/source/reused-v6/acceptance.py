"""Future explicit operator consent binding. No discovery, EULA read or acceptance at import."""
from dataclasses import asdict, dataclass, fields
import hashlib
import json
import re
import time

from capture_protocol import Refusal, require

PURPOSE = 'minecraft26.3-seed0-origin-partial-poststop-v1'
WORLD = '/world/seed0-origin-001'
CAPTURE = '/tmp/ironleaf-reference-capture-20261019'
JAR_SHA256 = 'd052f14d7a173734fba553711e5b570162e2f2a313267ee31a21b975a679be64'
JDK_TREE = '9ddec1e587fccfc8dd5c483ad7000956a5fcd68caab1ead710ae3c5b7f91536c'
ACCEPTED_EULA_BYTES = b'eula=true\n'  # Written only in the future validated conditional path.


@dataclass(frozen=True)
class Acceptance:
    purpose: str
    human_eula_acceptance: bool
    human_run_consent: bool
    human_record_sha256: str
    jar_sha256: str
    jdk_tree_sha256: str
    source_scope_sha256: str
    world_path: str
    capture_path: str
    eula_bytes_sha256: str
    run_token: str
    issued_utc_epoch: int
    expires_utc_epoch: int

    def canonical(self):
        return json.dumps(asdict(self), sort_keys=True, separators=(',', ':'), ensure_ascii=True).encode()

    def sha256(self):
        return hashlib.sha256(self.canonical()).hexdigest()

    def validate(self, expected_scope, expected_receipt_sha256, now=None):
        now = time.time() if now is None else now
        require(self.sha256() == expected_receipt_sha256, 'acceptance_receipt_identity')
        require(type(self.human_eula_acceptance) is bool and self.human_eula_acceptance is True and
                type(self.human_run_consent) is bool and self.human_run_consent is True,
                'both_explicit_human_acceptance_and_run_consent_required')
        require(self.purpose == PURPOSE and self.jar_sha256 == JAR_SHA256 and
                self.jdk_tree_sha256 == JDK_TREE and self.source_scope_sha256 == expected_scope and
                self.world_path == WORLD and self.capture_path == CAPTURE, 'acceptance_out_of_scope')
        require(self.eula_bytes_sha256 == hashlib.sha256(ACCEPTED_EULA_BYTES).hexdigest(), 'accepted_eula_bytes_identity')
        for value in (expected_scope, self.human_record_sha256):
            require(isinstance(value, str) and re.fullmatch(r'[0-9a-f]{64}', value) is not None and value != '0' * 64,
                    'acceptance_scope_or_human_record_digest')
        require(isinstance(self.run_token, str) and re.fullmatch(r'[0-9a-f]{32}', self.run_token) is not None,
                'acceptance_run_token')
        require(type(self.issued_utc_epoch) is int and type(self.expires_utc_epoch) is int and
                0 < self.expires_utc_epoch - self.issued_utc_epoch <= 3600 and
                self.issued_utc_epoch <= now and now + 300 <= self.expires_utc_epoch,
                'acceptance_expired_not_yet_valid_or_insufficient_run_window')
        return self


def decode(data):
    require(isinstance(data, bytes) and len(data) <= 4096, 'acceptance_receipt_bound')
    def unique_pairs(pairs):
        result = {}
        for key, value in pairs:
            require(key not in result, 'duplicate_acceptance_key')
            result[key] = value
        return result
    value = json.loads(data, object_pairs_hook=unique_pairs)
    require(isinstance(value, dict) and set(value) == {field.name for field in fields(Acceptance)},
            'acceptance_schema')
    return Acceptance(**value)


def validate_optional(value, scope, digest, now=None):
    require(type(value) is Acceptance, 'acceptance_missing_or_untyped')
    return value.validate(scope, digest, now)
