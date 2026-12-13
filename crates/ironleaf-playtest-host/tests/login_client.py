"""Offline protocol-777 client vectors. Only the ephemeral public key touches disk."""
import hashlib
from pathlib import Path
import subprocess
import sys
import tempfile


def openssl(data, *args):
    return subprocess.run(
        ["openssl", *args], input=data, stdout=subprocess.PIPE, check=True, timeout=2
    ).stdout


# Uncompressed Encryption Request, empty server ID, RSA-1024 SPKI, four-byte
# challenge and online mode. Assert the wire bytes independently of Rust.
hello = sys.stdin.buffer.read(175)
assert len(hello) == 174 and hello[:6] == b"\xac\x01\x01\x00\xa2\x01"
assert hello[168] == 4 and hello[-1] == 1
public_key = hello[6:168]
challenge = bytearray(hello[169:173])
if sys.argv[1] == "wrong-token":
    challenge[0] ^= 1

# Public, deterministic test vector. Never used for a real connection.
secret = bytes(range(16))
digest = hashlib.sha1(secret + public_key).digest()
server_id = format(int.from_bytes(digest, "big", signed=True), "x")
with tempfile.TemporaryDirectory() as directory:
    path = Path(directory) / "public.der"
    path.write_bytes(public_key)
    options = ("pkeyutl", "-encrypt", "-pubin", "-keyform", "DER", "-inkey", path,
               "-pkeyopt", "rsa_padding_mode:pkcs1")
    key = openssl(secret, *options)
    token = openssl(challenge, *options)
    assert len(key) == len(token) == 128

# KEY followed immediately by ciphertext. Each direction starts with its
# own IV and retains state across reads and frame boundaries.
cipher = ("enc", "-aes-128-cfb8", "-K", secret.hex(), "-iv", secret.hex(), "-nopad")
response = b"\x85\x02\x01\x80\x01" + key + b"\x80\x01" + token
incoming = openssl(b"\x02\x00\x03", *cipher)  # LoginAcknowledged after compression
if sys.argv[1] == "refusal":
    reason = b'{"text":"Authentication unavailable"}'
    outbound = bytes([len(reason) + 2, 0, len(reason)]) + reason
else:
    # SetCompression (256), then LoginFinished below threshold, no properties.
    finished = b"\x00\x02" + bytes([1]) * 16 + b"\x0cIronleafTest\x00" + bytes([2]) * 16
    outbound = b"\x03\x03\x80\x02" + bytes([len(finished)]) + finished
outgoing = openssl(outbound, *cipher)
sys.stdout.buffer.write(server_id.encode("ascii") + b"\n" + response + incoming + outgoing)
