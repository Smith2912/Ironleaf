"""Read-only admission of one newly running reviewed hold, before save upload."""
from pathlib import Path
import datetime
import hashlib
import json
import re
import subprocess
import sys
import threading
import time
root = Path(__file__).resolve().parent
assert len(sys.argv) == 2
deployment = sys.argv[1]
uuid = r'[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}'
assert re.fullmatch(uuid, deployment) and deployment != 'cb194edb-9299-4fe1-8f94-dc1d3478c140'
platform_path = root / ('cadence5fcd-new-platform-' + deployment + '.json')
platform_bytes = platform_path.read_bytes()
platform = json.loads(platform_bytes)
service = platform['describe']
assert service['service']['id'] == '0da3f945-d423-467c-8936-863013def4dc'
assert service['environment']['id'] == '32097378-36b9-45c6-8ecc-ef9d3244a4dd'
assert service['latestDeployment']['id'] == deployment and service['latestDeployment']['status'] == 'SUCCESS'
assert service['staged'] is None and service['service']['state'] == 'live'
assert service['config']['source'] == {'repo': 'Smith2912/Ironleaf', 'branch': 'codex/live405-cadence-repair-20261020', 'commitSha': '5fcd73d88af055870abf0a5451fbb272926bddc6'}
catalog = json.loads((root / 'cadence5fcd-preservation-command-catalog.json').read_text())
assert service['config']['deploy']['startCommand'] == catalog['startCommand']
assert service['config']['deploy']['limitOverride']['containers'] == {'cpu': 1, 'memoryBytes': 2000000000}
assert service['config']['deploy']['restartPolicyType'] == 'NEVER'
environment = platform['environment_status']
assert environment['environment']['id'] == service['environment']['id']
status = next(row for row in environment['services'] if row['serviceId'] == service['service']['id'])
assert status['state'] == 'online' and status['replicaStatus'] == {'total': 1, 'running': 1, 'crashed': 0}
command = '''set -eu
[ "${RAILWAY_PROJECT_ID-}" = 1b356c1f-9ae3-4808-a6c1-1ae35a36d812 ]
[ "${RAILWAY_ENVIRONMENT_ID-}" = 32097378-36b9-45c6-8ecc-ef9d3244a4dd ]
[ "${RAILWAY_SERVICE_ID-}" = 0da3f945-d423-467c-8936-863013def4dc ]
[ "${RAILWAY_DEPLOYMENT_ID-}" = __DEPLOYMENT__ ]
[ "${IRONLEAF_SESSION_ROOT-}" = /app ]
[ "${IRONLEAF_SESSION_EPOCH-}" = 5 ]
[ "${IRONLEAF_YARD_PROFILE-legacy8}" = legacy8 ]
[ "$(id -u)" = 0 ]
hold=/tmp/ironleaf-restore-5fcd73d8
[ -d "$hold" ] && [ ! -L "$hold" ]
[ "$(stat -c %a "$hold")" = 700 ]
hold_uid=$(stat -c %u "$hold")
case "$hold_uid" in 0|2626) ;; *) exit 78 ;; esac
[ -f "$hold/waiting" ] && [ ! -L "$hold/waiting" ]
[ "$(stat -c %h:%s:%u "$hold/waiting")" = "1:37:$hold_uid" ]
[ "$(cat "$hold/waiting")" = "$RAILWAY_DEPLOYMENT_ID" ]
age=$(($(date +%s) - $(stat -c %Y "$hold/waiting")))
[ "$age" -ge 0 ] && [ "$age" -le 240 ]
[ ! -e "$hold/release" ] && [ ! -L "$hold/release" ]
[ -d /app ] && [ ! -L /app ]
[ -z "$(find /app -mindepth 1 -maxdepth 1 -print -quit)" ]
for table in /proc/net/tcp /proc/net/tcp6; do
  [ -r "$table" ]
  [ "$(awk 'NR>1 && $2 ~ /:63DD$/ && ($4 == "01" || $4 == "0A") {n++} END {print n+0}' "$table")" = 0 ]
done
printf 'HELD %s %s %s %s\n' "$RAILWAY_DEPLOYMENT_ID" "${RAILWAY_REPLICA_ID-}" "$hold_uid" "$age"
'''.replace('__DEPLOYMENT__', deployment)
args = ['ssh', '-T', '-o', 'BatchMode=yes', '-o', 'ConnectTimeout=10', '-o', 'StrictHostKeyChecking=yes', '-i', r'C:\Users\theso\.ssh\ironleaf_railway_whitelist_20261011_ed25519', '5242ad13-8951-400d-9f57-971d934ade12@ssh.railway.com', command]
started = time.monotonic()
process = subprocess.Popen(args, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
timed_out = threading.Event()
overflow = threading.Event()
streams = {}
def stop_on_deadline():
    timed_out.set()
    if process.poll() is None:
        process.kill()
def read_bounded(name, stream):
    chunks = bytearray()
    while len(chunks) < 4097:
        block = stream.read(4097 - len(chunks))
        if not block:
            break
        chunks.extend(block)
    streams[name] = bytes(chunks)
    if len(chunks) > 4096:
        overflow.set()
        if process.poll() is None:
            process.kill()
timer = threading.Timer(30, stop_on_deadline)
timer.daemon = True
readers = [threading.Thread(target=read_bounded, args=(name, stream), daemon=True)
           for name, stream in [('stdout', process.stdout), ('stderr', process.stderr)]]
timer.start()
for reader in readers:
    reader.start()
process.wait()
timer.cancel()
for reader in readers:
    reader.join(timeout=2)
stdout = streams.get('stdout', b'')
stderr = streams.get('stderr', b'')
complete = not any(reader.is_alive() for reader in readers)
match = re.fullmatch('HELD ' + deployment + ' (' + uuid + r') (0|2626) (\d+)\r?\n', stdout.decode(errors='replace'))
probe = {'deployment_id': deployment, 'utc': datetime.datetime.now(datetime.timezone.utc).isoformat(), 'exit_code': process.returncode, 'stdout': stdout[:4096].decode(errors='replace'), 'stderr': stderr[:4096].decode(errors='replace'), 'maximum_seconds': 30, 'elapsed_seconds': time.monotonic() - started, 'pid': process.pid, 'stopped': process.poll() is not None, 'timed_out': timed_out.is_set(), 'output_overflow': overflow.is_set(), 'reader_threads_complete': complete, 'remote_writes': 0, 'pumpkin_access': False}
with (root / ('cadence5fcd-held-probe-' + deployment + '.json')).open('x', encoding='ascii') as stream:
    json.dump(probe, stream, indent=2)
assert process.returncode == 0 and not timed_out.is_set() and not overflow.is_set() and complete and match is not None, 'STOP: new hold identity or namespace is unproved'
admission = {'schema': 'ironleaf-new-held-container-admission-v1', 'utc': probe['utc'], 'deployment_id': deployment,
             'replica_id': match.group(1), 'hold_uid': int(match.group(2)), 'hold_age_seconds': int(match.group(3)),
             'source_sha': '5fcd73d88af055870abf0a5451fbb272926bddc6',
             'platform_ready': True, 'hold_verified': True, 'empty_app_verified': True,
             'no_worker_listener': True, 'platform_proof_sha256': hashlib.sha256(platform_bytes).hexdigest(),
             'scope': 'Read-only live platform and exact new hold verification. Save not uploaded; native startup not yet accepted.'}
output = root / ('cadence5fcd-held-deployment-admission-' + deployment + '.json')
with output.open('x', encoding='ascii') as stream:
    json.dump(admission, stream, indent=2)
print(json.dumps(admission))
