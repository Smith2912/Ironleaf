#!/usr/bin/env python3
"""Run only Ironleaf's isolated Linux test fixture. No live host or save input.

Workload description https://docs.pumpkinmc.org/about/benchmarks
Usage and measurement boundaries are in docs/SERVER_BENCHMARKS.md.
"""

import argparse
import json
import os
from pathlib import Path
import queue
import re
import socket
import statistics
import subprocess
import threading
import time


PREFIX = "multiplayer_server::streaming::benchmarks::"
NOW = time.perf_counter
CLOCK = os.sysconf("SC_CLK_TCK")
# Provide only the synthetic workload settings to the test binary.
ENV = {"PATH": os.defpath, "LC_ALL": "C.UTF-8"}


def emit(event, **fields):
    print("PERF_JSON", json.dumps(dict(event=event, **fields), sort_keys=True), flush=True)


def value(path, fallback=""):
    try:
        return Path(path).read_text().strip()
    except OSError:
        return fallback


def cpu_layout():
    available = sorted(os.sched_getaffinity(0))
    # Group siblings before partitioning to avoid sharing a core if topology is visible.
    groups = {}
    for cpu in available:
        key = value(f"/sys/devices/system/cpu/cpu{cpu}/topology/thread_siblings_list", str(cpu))
        groups.setdefault(key, []).append(cpu)
    layout = [n for group in groups.values() for n in group]
    quota = value("/sys/fs/cgroup/cpu.max").split()
    budget = len(layout)
    if len(quota) == 2 and quota[0].isdigit() and int(quota[1]) > 0:
        budget = min(budget, max(1, int(quota[0]) // int(quota[1])))
    budget = min(budget, 24)
    cpu = next((line.split(":", 1)[1].strip() for line in value("/proc/cpuinfo").splitlines()
                if line.startswith("model name")), "unknown")
    emit("hardware", model=cpu, affinity=layout[:24], logical_available=len(layout),
         budget=budget, cpu_max=quota, memory_max=value("/sys/fs/cgroup/memory.max"),
         clock_hz=CLOCK, kernel=os.uname().release)
    return layout[:budget]


def memory(pid):
    result = {}
    for name, field in [("status", "VmRSS"), ("smaps_rollup", "Pss")]:
        lines = value(f"/proc/{pid}/{name}").splitlines()
        kb = next((int(s.split()[1]) for s in lines if s.startswith(field + ":")), None)
        result[field.lower() + "_mib"] = None if kb is None else round(kb / 1024, 2)
    return result


def cpu_seconds(pid):
    fields = Path(f"/proc/{pid}/stat").read_text().rsplit(")", 1)[1].split()
    return (int(fields[11]) + int(fields[12])) / CLOCK


def test(binary, name):
    return [str(binary), "--ignored", "--exact", "--test-threads=1", "--nocapture", PREFIX + name]


class Child:
    def __init__(self, binary, role, cores, mode, **settings):
        command = ["taskset", "-c", ",".join(map(str, cores))]
        command += test(binary, "socket_load::socket_benchmark_" + role)
        env = dict(ENV, IRONLEAF_BENCHMARK=mode)
        env.update({"IRONLEAF_LOAD_" + k.upper(): str(v) for k, v in settings.items()})
        self.messages = queue.Queue()
        self.role = role
        self.started = NOW()
        self.proc = subprocess.Popen(command, env=env, stdin=subprocess.PIPE,
                                     stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
                                     text=True, encoding="utf-8")
        self.reader = threading.Thread(target=self.read, daemon=True)
        self.reader.start()

    def read(self):
        try:
            for line in self.proc.stdout:
                if "PERF " in line:
                    self.messages.put(line.split("PERF ", 1)[1].strip())
                elif "Ironleaf capacity" in line:
                    print(line.strip(), flush=True)
                elif line.strip() and not line.startswith(("running 1 test", "test result:", "ok")):
                    print(self.role, line.rstrip()[:600], flush=True)
        finally:
            self.messages.put("eof")

    def wait(self, key, deadline):
        try:
            msg = self.messages.get(timeout=max(0, deadline - NOW()))
        except queue.Empty as error:
            raise RuntimeError(f"{self.role} timed out waiting for {key}") from error
        tag, *fields = msg.split()
        if tag != key:
            raise RuntimeError(f"{self.role} expected {key}, got {msg}")
        return dict(part.split("=", 1) for part in fields)

    def command(self, key):
        self.proc.stdin.write(key + "\n")
        self.proc.stdin.flush()
        if key != "stop":
            return self.wait(key, NOW() + 15)

    def sample(self):
        return {k: float(v) if "." in v else int(v) for k, v in self.command("sample").items()}

    def end(self):
        if self.proc.poll() is None:
            try:
                self.proc.wait(timeout=1)
            except subprocess.TimeoutExpired:
                self.proc.kill()
        self.proc.wait(timeout=10)
        self.reader.join(timeout=2)
        self.proc.stdin.close()
        self.proc.stdout.close()


def launch(binary, cores, mode):
    server = Child(binary, "server", cores, mode)
    try:
        port = int(server.wait("ready", NOW() + 120)["port"])
        with socket.create_connection(("127.0.0.1", port), timeout=5):
            elapsed = 1000 * (NOW() - server.started)
        return server, port, elapsed
    except BaseException:
        server.end()
        raise


def shutdown(server):
    # Popen.wait(timeout=...) can poll with a long backoff on older Python.
    guard = threading.Timer(30, server.proc.kill)
    guard.start()
    try:
        start = NOW()
        server.command("stop")
        if server.proc.wait():
            raise RuntimeError("fixture failed to stop normally")
        return 1000 * (NOW() - start)
    finally:
        guard.cancel()


def boot(binary, cores):
    runs = []
    for _ in range(3):
        server, _, elapsed = launch(binary, cores, "boot")
        try:
            usage = memory(server.proc.pid)
            runs.append(dict(boot_ms=round(elapsed, 3), stop_ms=round(shutdown(server), 3), **usage))
        finally:
            server.end()
    emit("lifecycle", cpus=len(cores), runs=runs,
         boot_ms=statistics.median(s["boot_ms"] for s in runs),
         stop_ms=statistics.median(s["stop_ms"] for s in runs))


def cold_views(binary, cores, repeats):
    """Fresh process per run, no pre-generation. The TCP client shares the quota."""
    queued = []
    delivered = []
    for trial in range(1, repeats + 1):
        command = ["taskset", "-c", ",".join(map(str, cores))]
        command += test(binary, "stream_unexplored_view")
        run = subprocess.run(command, env=ENV, timeout=200, stdout=subprocess.PIPE,
                             stderr=subprocess.STDOUT, text=True)
        for line in run.stdout.splitlines():
            if any(t in line for t in ("capacity", "cold timeline", "unexplored streaming")):
                print(line, flush=True)
        match = re.search(r"at_1_9_201_625=\[([^\]]+)\] generated=(\d+)", run.stdout)
        if run.returncode or not match or int(match[2]) < 729:
            raise RuntimeError(f"unexplored view failed {run.stdout[-1000:]}")
        times = [round(float(n) * {"s": 1000, "ms": 1, "µs": 0.001, "ns": 1e-6}[unit], 4)
                 for n, unit in re.findall(r"Some\(([\d.]+)([µa-z]+)\)", match[1])]
        if len(times) != 4:
            raise RuntimeError(f"missing milestones {match[1]}")
        queued.append(times[-1])
        emit("queue", trial=trial, generated=int(match[2]), ms=times)
        server, port, _ = launch(binary, cores, "cold")
        client = None
        try:
            client = Child(binary, "clients", cores, "cold", port=port, first=1, count=1)
            deadline = NOW() + 150
            bot = client.wait("bot", deadline)
            ack = server.wait("delivered", deadline)
            if bot != {"chunks": "625", "id": "1"} or int(ack["generated"]) < 729:
                raise RuntimeError("TCP load did not cover the full square")
            delivered.append(float(ack["ms"]))
            emit("tcp", trial=trial, chunks=625, generated=int(ack["generated"]),
                 ack_ms=delivered[-1], corrections=int(ack["corrections"]),
                 **memory(server.proc.pid))
            if int(ack["corrections"]):
                raise RuntimeError("unexpected position correction")
            shutdown(server)
        finally:
            server.end()
            if client is not None:
                client.end()
    emit("cold_median", trials=repeats, queue_ms=statistics.median(queued),
         tcp_ms=statistics.median(delivered))


def steady(server, count, mode, cpus, window, strict):
    deadline = NOW() + 120
    while True:
        initial = server.sample()
        if initial["ready"] == count and initial["light_pending"] == 0:
            break
        if NOW() > deadline:
            raise RuntimeError(f"incomplete server views {initial}")
        time.sleep(0.1)
    if window == 1:
        emit("ramp", cpus=cpus, mode=mode, clients=count, max_gap_ms=initial["window_gap_ms"],
             gaps_100ms=initial["gaps_100ms"], ticks=initial["window_ticks"],
             **{key: v for key, v in initial.items() if key.startswith("peak_") and key.endswith("_ms")})
    start = NOW()
    server.command("begin")
    time.sleep(5)
    pid = server.proc.pid
    t0, c0 = NOW(), cpu_seconds(pid)
    time.sleep(3)
    t1, c1 = NOW(), cpu_seconds(pid)
    sample = server.sample()
    duration = NOW() - start
    sample.update(memory(pid))
    sample.update(cpus=cpus, mode=mode, stress_only=count > 64, elapsed_s=round(duration, 4),
                  cpu_pct=round((c1 - c0) * 100 / ((t1 - t0) * cpus), 3),
                  accepted_hz=round(sample["moves"] / (duration * count), 3),
                  swing_hz=round(sample["swings"] / (duration * count), 3),
                  new_chunks=sample["chunks"] - initial["chunks"],
                  new_corrections=sample["corrections"] - initial["corrections"])
    checks = dict(
        all_connected=sample["clients"] == sample["ready"] == count,
        all_moving=sample["min_moves"] >= 18 * duration and sample["accepted_hz"] >= 19.5,
        all_swinging=sample["min_swings"] >= 18 * duration and sample["swing_hz"] >= 19.5,
        stable=sample["new_chunks"] == sample["new_corrections"] == sample["light_pending"] == 0,
        complete=sample["ticks"] == 100 and sample["sim"] == 8,
        cramming=sample["max_cramming"] == (256 if count > 24 * sample["regions"] else 24),
        regions=sample["regions"] == (8 if mode == "regions" else 1),
        cadence=sample["tps"] >= 19.5,
    )
    if strict:
        checks.update(full_window=sample["window_tps"] >= 19.9 and sample["window_ticks"] >= 159,
                      no_stalls=sample["gaps_100ms"] == 0,
                      swing_delivery=sample["swing_ticks"] >= count * 0.9 * sample["window_ticks"])
        if window == 1:
            checks["join_cadence"] = initial["gaps_100ms"] == 0
    failed = [name for name, ok in checks.items() if not ok]
    emit("step", **sample, window=window, failed=failed)
    return not failed


def tier(binary, cores, cpus, mode, maximum, *, control=False):
    strict = control or cpus == 16
    server_cores, client_cores = cores[:cpus], cores[cpus:]
    emit("start", server=server_cores, clients=client_cores, mode=mode)
    server, port, _ = launch(binary, server_cores, mode)
    clients = []
    count = passed = connected = 0
    failed_steps = []
    try:
        for count in (20, 50, 64, 100, 150, 200, 250):
            if count > maximum:
                break
            server.command("ramp")
            start = NOW()
            client = Child(binary, "clients", client_cores, mode, port=port,
                           first=connected + 1, count=count - connected)
            clients.append(client)
            seen = set()
            for _ in range(count - connected):
                bot = client.wait("bot", start + 150)
                if bot["chunks"] != "289":
                    raise RuntimeError(f"unexpected view {bot}")
                seen.add(int(bot["id"]))
            if seen != set(range(connected + 1, count + 1)):
                raise RuntimeError("incomplete client roster")
            emit("joined", clients=count, seconds=round(NOW() - start, 4), cpus=cpus, mode=mode)
            connected = count
            windows = 3 if strict and count == 250 else 1
            # Retain every failed step, but collect the target population
            # even after a timing miss. Socket and roster errors still abort.
            checks = [steady(server, count, mode, cpus, i + 1, strict) for i in range(windows)]
            if all(checks):
                passed = count
            else:
                failed_steps.append(count)
                if not strict:
                    break
        elapsed = shutdown(server)
        emit("end", cpus=cpus, mode=mode, stop_loaded_ms=round(elapsed, 3),
             passed=passed, failed_steps=failed_steps)
    except (RuntimeError, OSError, subprocess.TimeoutExpired) as error:
        emit("aborted", cpus=cpus, mode=mode, clients=count, passed=passed, error=str(error)[:500])
        if not passed or strict:
            raise
    finally:
        server.end()
        for client in clients:
            client.end()
    return 0 if strict and failed_steps else passed


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path)
    modes = parser.add_mutually_exclusive_group()
    modes.add_argument("--full", action="store_true")
    modes.add_argument("--qualify", action="store_true")
    parser.add_argument("--verify-regions", action="store_true")
    args = parser.parse_args()
    binary = args.binary.resolve(strict=True)
    cores = cpu_layout()
    if len(cores) < 3:
        raise RuntimeError("need two server CPUs and an isolated load generator")
    if args.qualify:
        if len(cores) != 24:
            raise RuntimeError("qualification needs 16 server CPUs and eight client CPUs")
        failures = []
        for mode in ("shared", "regions"):
            try:
                if tier(binary, cores, 16, mode, 250) != 250:
                    failures.append(mode)
            except (RuntimeError, OSError, subprocess.TimeoutExpired) as error:
                emit("failed", mode=mode, error=str(error)[:500])
                failures.append(mode)
        emit("complete", qualification=True, failures=failures)
        if failures:
            raise SystemExit(f"failed qualification for {failures}")
        return
    boot(binary, cores)
    failures = []
    try:
        cold_views(binary, cores, 5 if args.full else 1)
    except (RuntimeError, OSError, subprocess.TimeoutExpired) as error:
        emit("failed", mode="cold", error=str(error)[:500])
        failures.append("cold")
    tiers = [(2, "shared")]
    if args.full:
        tiers += [(8, "shared"), (16, "regions")]
    if args.verify_regions:
        tiers.append((2, "regions"))
    for cpus, mode in tiers:
        if cpus >= len(cores):
            emit("skipped", cpus=cpus, mode=mode, reason="insufficient CPUs")
            continue
        try:
            maximum = 250 if args.full and (mode == "shared" or cpus == 16) else 64
            required = 250 if mode == "regions" and cpus == 16 else 64
            if tier(binary, cores, cpus, mode, maximum) < required:
                failures.append((cpus, mode))
        except (RuntimeError, OSError, subprocess.TimeoutExpired) as error:
            emit("failed", cpus=cpus, mode=mode, error=str(error)[:500])
            failures.append((cpus, mode))
    # A four-core control under the same full-window rules as Railway.
    # Keep the mandatory 64-client checks above intact. Report timing
    # separately on shared runners. Protocol and socket errors still fail CI.
    controls = []
    if args.verify_regions and not args.full and len(cores) >= 4:
        for trial in range(1, 4):
            for mode in ("shared", "regions"):
                emit("control_start", trial=trial, mode=mode)
                passed = tier(binary, cores[:4], 2, mode, 250, control=True)
                controls.append(dict(trial=trial, mode=mode, qualified=passed == 250))
                emit("control_end", **controls[-1])
    emit("complete", full=args.full, failures=failures, controls=controls)
    if failures:
        raise SystemExit(f"incomplete cold view or load target for {failures}")


if __name__ == "__main__":
    main()
