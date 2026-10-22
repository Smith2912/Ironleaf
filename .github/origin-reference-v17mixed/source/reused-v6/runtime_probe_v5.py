"""V5 profile derivative of pinned ORIGINAL probe; only tmpfs policy differs.
Frozen original remains unchanged. Private16MiB executable /tmp is the sole
new execution exception; /world224MiB and /exports128MiB retain noexec.
All UID/capability/route/cgroup/IPC/rlimit/ownership checks are inherited.
No helper entrypoint or scratch stress runs in the standard-server capsule.
"""
import errno
import ipaddress
import json
import os
from pathlib import Path
import re
import resource
import signal
import socket
import stat
import time

MIB = 1024 * 1024
PROXY_KEYS = tuple(prefix + suffix for prefix in ("HTTP", "HTTPS", "ALL", "NO", "FTP") for suffix in ("_PROXY",))
PROXY_KEYS += tuple(key.lower() for key in PROXY_KEYS)
ROOTS = {"/world": 224 * MIB, "/exports": 128 * MIB, "/tmp": 16 * MIB}
AUXILIARY_MASKS = {"/dev/mqueue": 4096}
MEMORY = 2304 * MIB
MASKS = {"/proc/kcore", "/proc/keys", "/proc/timer_list", "/proc/latency_stats", "/proc/sched_debug", "/proc/interrupts"}


class Refusal(Exception):
    pass


def require(condition, reason):
    if not condition:
        raise Refusal(reason)


def unescape(value):
    return re.sub(r"\\([0-7]{3})", lambda match: chr(int(match[1], 8)), value)


def mounts(text):
    rows = []
    for line in text.splitlines():
        left, right = line.split(" - ", 1)
        fields, tail = left.split(), right.split()
        require(len(fields) >= 6 and len(tail) >= 3, "malformed_mountinfo")
        rows.append({"root": unescape(fields[3]), "path": unescape(fields[4]), "options": fields[5].split(","), "type": tail[0]})
    require(0 < len(rows) <= 128, "mount_count_out_of_bounds")
    require(len({r["path"] for r in rows}) == len(rows), "stacked_mounts_not_qualified")
    return rows


def classify_mount(row, info):
    """info comes from stat/access; no writes are attempted at auxiliary mounts."""
    path, kind = row["path"], row["type"]
    if path in ROOTS:
        require(kind == "tmpfs" and row["root"] == "/" and "rw" in row["options"], "work_mount_not_private_tmpfs")
        require(info["directory"] and info["uid"] == 1000 and info["mode"] == 0o700 and info["writable"], "work_mount_custody")
        require(info["capacity"] == ROOTS[path], "work_mount_capacity")
        require({"nosuid", "nodev"} <= set(row["options"]), "work_mount_flags")
        require(("noexec" not in row["options"]) if path == "/tmp" else
                ("noexec" in row["options"]), "work_mount_execution_policy")
        return "bounded_user_storage"
    if path in AUXILIARY_MASKS:
        require(kind == "tmpfs" and row["root"] == "/" and "ro" in row["options"] and "rw" not in row["options"], "ipc_mask_not_read_only_tmpfs")
        require({"nosuid", "nodev", "noexec"} <= set(row["options"]), "ipc_mask_flags")
        require(info["directory"] and info["uid"] == 0 and info["gid"] == 0 and info["mode"] == 0 and not info["writable"], "ipc_mask_custody")
        require(info["capacity"] == AUXILIARY_MASKS[path], "ipc_mask_capacity")
        return "read_only_ipc_storage_mask"
    if "rw" not in row["options"]:
        return "read_only"
    if path == "/proc" and kind == "proc" and not info["writable"]:
        return "kernel_process_interface"
    if path in ("/dev", "/dev/pts") and kind == {"/dev": "tmpfs", "/dev/pts": "devpts"}[path] and info["directory"] and not info["writable"]:
        return "device_namespace_not_user_storage"
    if path in ("/etc/hosts", "/etc/hostname", "/etc/resolv.conf") and info["regular"] and not info["writable"]:
        return "generated_runtime_file_not_user_writable"
    if path in MASKS and info["null_device"]:
        return "kernel_mask_null_device"
    raise Refusal("unexpected_writable_mount:" + path)


def validate_routes(ipv4_text, ipv6_text):
    result = {"ipv4_rows": 0, "ipv6_rows": 0, "unreachable_ipv6_rows": 0}
    for line in ipv4_text.splitlines()[1:]:
        fields = line.split()
        if not fields:
            continue
        require(len(fields) >= 8 and fields[0] == "lo", "external_ipv4_interface_route")
        destination = ipaddress.IPv4Address(int(fields[1], 16).to_bytes(4, "little"))
        gateway = ipaddress.IPv4Address(int(fields[2], 16).to_bytes(4, "little"))
        mask = int(fields[7], 16)
        require(destination.is_loopback and int(gateway) == 0 and mask != 0, "non_loopback_ipv4_route")
        result["ipv4_rows"] += 1
    for line in ipv6_text.splitlines():
        fields = line.split()
        if not fields:
            continue
        require(len(fields) == 10 and fields[9] == "lo", "external_ipv6_interface_route")
        destination, gateway = ipaddress.IPv6Address(int(fields[0], 16)), ipaddress.IPv6Address(int(fields[4], 16))
        flags = int(fields[8], 16)
        if flags & 0x200:  # RTF_REJECT: the kernel's unreachable default is not an external route.
            result["unreachable_ipv6_rows"] += 1
        else:
            require(destination.is_loopback and fields[1] == "80" and int(gateway) == 0, "non_loopback_ipv6_route")
        result["ipv6_rows"] += 1
    return result


def validate_cgroup(values):
    require(values["memory.max"] == str(MEMORY), "memory_max_mismatch")
    require(values["memory.swap.max"] == "0", "swap_not_disabled")
    require(values["pids.max"] == "64", "pids_max_mismatch")
    quota, period = values["cpu.max"].split()
    require(quota != "max" and int(period) > 0 and int(quota) == 2 * int(period), "cpu_quota_not_two")


def fill_until_enospc(directory, capacity, write=os.write, opener=os.open, closer=os.close, unlink=os.unlink):
    """Only a fixed owned filename; no more than capacity+one page is attempted."""
    filename = directory + "/refqual-enospc.bin"
    descriptor = opener(filename, os.O_WRONLY | os.O_CREAT | os.O_EXCL | os.O_NOFOLLOW, 0o600)
    written = 0
    calls = 0
    enospc = False
    block = bytes(MIB)
    try:
        while written < capacity + 4096:
            calls += 1
            require(calls <= (capacity + MIB - 1) // MIB + 3, "tmpfs_write_call_bound")
            piece = block[:min(len(block), capacity + 4096 - written)]
            try:
                count = write(descriptor, piece)
            except OSError as error:
                if error.errno == errno.ENOSPC:
                    enospc = True
                    break
                raise
            require(0 < count <= len(piece), "invalid_write_progress")
            written += count
        require(enospc and 0 < written <= capacity, "tmpfs_did_not_enforce_capacity")
    finally:
        closer(descriptor)
        unlink(filename)
    return {"filename": filename, "written_bytes": written, "write_calls": calls, "enospc": True, "removed": True}


def read_small(path, maximum=16384):
    with open(path, "r", encoding="utf-8") as handle:
        value = handle.read(maximum + 1)
    require(len(value) <= maximum, "kernel_metadata_too_large")
    return value


def inspect_runtime():
    require(os.getresuid() == (1000, 1000, 1000) and os.getresgid() == (1000, 1000, 1000), "uid_gid_mismatch")
    require(0 not in os.getgroups(), "root_supplementary_group")
    require(all(key in os.environ and os.environ[key] == "" for key in PROXY_KEYS), "proxy_not_explicitly_empty")
    status = dict(line.split(":", 1) for line in read_small("/proc/self/status").splitlines() if ":" in line)
    for name in ("CapInh", "CapPrm", "CapEff", "CapBnd", "CapAmb"):
        require(int(status[name].strip(), 16) == 0, "nonzero_capability:" + name)
    require(status["NoNewPrivs"].strip() == "1" and status["Seccomp"].strip() == "2", "process_security_flags")
    require(resource.getrlimit(resource.RLIMIT_NOFILE) == (128, 128), "fd_limit")
    require(resource.getrlimit(resource.RLIMIT_CORE) == (0, 0), "core_limit")
    for name in ("/run/docker.sock", "/var/run/docker.sock"):
        require(not os.path.lexists(name), "docker_socket_visible")
    for name in ("/dev/shm", "/dev/mqueue"):
        require(not os.path.exists(name) or not os.access(name, os.W_OK), "writable_shared_storage:" + name)
    interfaces = [name for _, name in socket.if_nameindex()]
    require(interfaces == ["lo"], "network_interfaces_not_loopback_only")
    network = validate_routes(read_small("/proc/net/route"), read_small("/proc/net/ipv6_route"))
    network["interfaces"] = interfaces
    rows = mounts(read_small("/proc/self/mountinfo", 65536))
    require(any(r["path"] == "/" and "ro" in r["options"] for r in rows), "root_not_read_only")
    require({r["path"] for r in rows if r["path"] in ROOTS} == set(ROOTS), "missing_work_mount")
    require({r["path"] for r in rows if r["path"] in AUXILIARY_MASKS} == set(AUXILIARY_MASKS), "missing_read_only_ipc_mask")
    for row in rows:
        path = row["path"]
        s = os.stat(path)
        info = {"directory": stat.S_ISDIR(s.st_mode), "regular": stat.S_ISREG(s.st_mode), "uid": s.st_uid, "gid": s.st_gid, "mode": stat.S_IMODE(s.st_mode), "writable": os.access(path, os.W_OK), "null_device": stat.S_ISCHR(s.st_mode) and os.major(s.st_rdev) == 1 and os.minor(s.st_rdev) == 3}
        if path in ROOTS or path in AUXILIARY_MASKS:
            fs = os.statvfs(path)
            info["capacity"] = fs.f_blocks * fs.f_frsize
        row["classification"] = classify_mount(row, info)
        row["user_writable_mountpoint"] = info["writable"]
    require(sum(r["classification"] == "bounded_user_storage" for r in rows) == 3, "unexpected_user_storage_count")
    cgroup_mounts = [r for r in rows if r["type"] == "cgroup2"]
    require(len(cgroup_mounts) == 1 and "ro" in cgroup_mounts[0]["options"], "cgroup_mount_not_read_only")
    membership = read_small("/proc/self/cgroup").strip()
    require(membership == "0::/", "private_cgroup_namespace_not_qualified")
    location = cgroup_mounts[0]["path"]
    values = {name: read_small(location + "/" + name, 512).strip() for name in ("memory.max", "memory.swap.max", "pids.max", "cpu.max", "cpuset.cpus.effective")}
    validate_cgroup(values)
    return {"uid": 1000, "gid": 1000, "capabilities_zero": True, "no_new_privileges": True, "seccomp_filter": True, "proxies_explicitly_empty": True, "network": network, "mounts": rows, "cgroup_configured_enforcement": values, "cpu_affinity_observed": sorted(os.sched_getaffinity(0)), "two_cpu_affinity_claimed": False, "namespaces": {name: os.readlink("/proc/self/ns/" + name) for name in ("net", "ipc", "mnt", "pid", "user", "cgroup")}}


def main():
    started = time.monotonic()
    def expired(_signum, _frame):
        raise Refusal("helper_30_second_deadline")
    signal.signal(signal.SIGALRM, expired)
    signal.alarm(30)
    report = {"schema": "ironleaf-original-runtime-qualification-v1", "status": "refused", "stress_oom_proof": False, "game_jvm_reference_execution": False}
    try:
        report.update(inspect_runtime())
        # All custody/mount/network/resource checks precede the first scratch write.
        report["tmpfs_checks"] = [fill_until_enospc(path, size) for path, size in ROOTS.items()]
        report["status"] = "passed"
    except Exception as error:
        report["error"] = type(error).__name__ + ":" + str(error)[:256]
    finally:
        signal.alarm(0)
    report["elapsed_seconds"] = time.monotonic() - started
    encoded = json.dumps(report, sort_keys=True, separators=(",", ":"))
    require(len(encoded.encode()) <= 65536, "helper_report_over_64k")
    print(encoded, flush=True)
    return 0 if report["status"] == "passed" else 1


if __name__ == "__main__":
    raise SystemExit(main())

def cgroup_diagnostics():
    """Bounded own-namespace counters only; unavailable never means zero events."""
    counters = {}
    try:
        require(os.getpid() == 1 and read_small("/proc/self/cgroup", 64).strip() == "0::/",
                "diagnostic_private_namespace")
        for parent in ("/sys", "/sys/fs", "/sys/fs/cgroup"):
            require(stat.S_ISDIR(os.lstat(parent).st_mode), "diagnostic_ancestor")
        for name in ("pids.current", "pids.max", "pids.events", "memory.events"):
            fd = os.open("/sys/fs/cgroup/" + name, os.O_RDONLY | os.O_NOFOLLOW)
            try:
                info = os.fstat(fd)
                require(stat.S_ISREG(info.st_mode) and info.st_nlink == 1,
                        "diagnostic_ordinary_file")
                raw = os.read(fd, 513)
                require(len(raw) <= 512, "diagnostic_read_cap")
                counters[name] = raw.decode("ascii").strip()
            finally:
                os.close(fd)
        return {"status": "observed", "counters": counters, "atomic_snapshot": False}
    except Exception as error:
        return {"status": "unavailable", "error": type(error).__name__,
                "counters": counters, "atomic_snapshot": False}

