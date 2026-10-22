"""Original bounded HOST official HTTP -> helper stdin stream; no disk copies.
Requires separately admitted exact canonical Docker child and common deadline.
This module has no entrypoint and does not open a connection at import.
"""
import hashlib
import signal
import time
import urllib.request

import runtime_stage as checks


def send_one(output, url, size, sha256, deadline, release_asset=False):
    checks.tick(deadline)
    opener = urllib.request.build_opener(urllib.request.ProxyHandler({}),
                                        checks.OfficialRedirects(release_asset))
    request = urllib.request.Request(url, headers={"User-Agent": "Ironleaf-reference-stage/1.0",
                                                  "Accept-Encoding": "identity"})
    hashes = (hashlib.sha256(), hashlib.sha1())
    sent = 0
    with opener.open(request, timeout=min(10, max(0.01, deadline - time.monotonic()))) as response:
        checks.require(response.status == 200 and response.headers.get("Content-Encoding", "identity") == "identity",
                       "official_artifact_HTTP_response")
        length = response.headers.get("Content-Length")
        checks.require(length is not None and length.isascii() and length.isdecimal()
                       and int(length) == size, "official_artifact_declared_size")
        while True:
            checks.tick(deadline)
            block = response.read1(min(65536, size - sent + 1))
            if not block:
                break
            sent += len(block)
            checks.require(sent <= size, "official_artifact_stream_cap")
            for digest in hashes:
                digest.update(block)
            checks.require(output.write(block) == len(block), "helper_stdin_short_write")
        checks.require(sent == size and hashes[0].hexdigest() == sha256, "official_artifact_stream_identity")
    return {"url": url, "bytes": sent, "sha256": hashes[0].hexdigest(), "sha1": hashes[1].hexdigest()}


def _send_artifacts(output, common_work_deadline):
    jre = send_one(output, checks.JRE_URL, checks.JRE_BYTES, checks.JRE_SHA256,
                   common_work_deadline, True)
    jar = send_one(output, checks.JAR_URL, checks.JAR_BYTES, checks.JAR_SHA256,
                   common_work_deadline)
    checks.require(jar["sha1"] == checks.JAR_SHA1, "official_Mojang_SHA1")
    checks.require(output.write(b"\x00") == 1, "artifact_end_marker_write")
    output.flush()
    checks.tick(common_work_deadline)
    return {"jre": jre, "jar": jar, "artifact_host_disk_bytes": 0,
            "maximum_user_artifact_block_bytes": 65536}


def send_artifacts(output, common_work_deadline, *, active_watchdog_handler=None):
    """At most64KiB user-space artifact block, no archive/JAR host filesystem copy.
    The watchdog also bounds a stalled HTTP response or helper pipe write. EOF is
    not sent: the helper later waits for a separate exact EXIT control frame.
    """
    if active_watchdog_handler is not None:
        # Collector's single absolute60s alarm must survive the two-stage read
        # ledger. Do not replace, pause, extend or restart an already armed timer.
        remaining, interval = signal.getitimer(signal.ITIMER_REAL)
        checks.require(callable(active_watchdog_handler)
                       and signal.getsignal(signal.SIGALRM) is active_watchdog_handler
                       and interval == 0 and 0 < remaining <= 60
                       and remaining <= common_work_deadline - time.monotonic(),
                       "qualified_active_collector_watchdog")
        return _send_artifacts(output, common_work_deadline)
    with checks.hard_deadline(common_work_deadline):
        return _send_artifacts(output, common_work_deadline)
