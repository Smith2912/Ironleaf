"""Original explicitly invoked one-origin worker; SOURCE ONLY until ROOT admits.
Usage is fixed: canonical Python -I -S -B run_worker.py
--execute-approved-origin SOURCE_MANIFEST.json ROOT_RUN_ADMISSION.json
Neither source availability nor this entry grants permission to run it.
"""
import time
STARTED = time.monotonic()

import hashlib
import json
import os
from pathlib import Path
import stat
import sys
import types

DOMAIN_SHA = "4cb86e70341f2c55587a87c00ceb24a7b4e4dc16d0536a5280535d99e33d75d2"
PROFILE = "ironleaf-origin-one512MiB-2cpu2304MiB64pids300s-v1"
MODULES = [("capture_profile", "capture_profile.py"),
           ("control_accounting", "control_accounting.py"),
           ("runtime_stage", "runtime_stage.py"), ("host_sender", "host_sender.py"),
           ("capsule_sources", "capsule_sources.py"), ("elf_inventory", "elf_inventory.py"),
           ("jre_inventory", "jre_inventory.py"), ("container_checks", "container_checks.py"),
           ("capture_engine", "capture_engine.py"), ("capture_controller", "capture_controller.py"),
           ("worker_watchdog", "worker_watchdog.py"),
           ("profile_contract", "provider/profile_contract.py"),
           ("host_python_collector", "provider/host_python_collector.py"),
           ("provider_view", "provider/provider_view.py"),
           ("worker_callbacks", "worker_callbacks.py")]


def require(condition, reason):
    if not condition:
        raise RuntimeError(reason)


def ordinary(path, directory=False):
    require(path.is_absolute() and ".." not in path.parts, "literal_absolute_owned_path")
    for index, part in enumerate([path, *path.parents]):
        info = part.lstat()
        require(stat.S_ISDIR(info.st_mode) if directory or index else stat.S_ISREG(info.st_mode),
                "ordinary_source_or_directory")
        require(info.st_uid in (0, os.geteuid()) and not info.st_mode & 0o022,
                "safe_source_ancestry_owner_mode")


def read(path, maximum, *, deadline=None):
    ordinary(path)
    fd = os.open(path, os.O_RDONLY | os.O_NOFOLLOW | os.O_CLOEXEC)
    try:
        before = os.fstat(fd)
        require(0 <= before.st_size <= maximum and before.st_nlink == 1, "bounded_single_link_source")
        data = bytearray()
        while True:
            require(time.monotonic() < (STARTED + 280 if deadline is None else deadline),
                    "source_common_work_deadline")
            block = os.read(fd, min(65536, maximum - len(data) + 1))
            if not block:
                break
            require(len(data) + len(block) <= maximum, "source_growth_refused")
            data.extend(block)
        after, leaf = os.fstat(fd), path.lstat()
        fields = lambda value: (value.st_dev, value.st_ino, value.st_mode, value.st_uid, value.st_gid,
                                value.st_nlink, value.st_size, value.st_mtime_ns, value.st_ctime_ns)
        require(fields(before) == fields(after) == fields(leaf) and len(data) == before.st_size,
                "source_identity_bookends")
        return bytes(data)
    finally:
        os.close(fd)


def decode(raw):
    def unique(pairs):
        result = {}
        for key, value in pairs:
            require(key not in result, "duplicate_source_or_admission_key")
            result[key] = value
        return result
    return json.loads(raw, object_pairs_hook=unique,
                      parse_constant=lambda _: (_ for _ in ()).throw(RuntimeError("nonfinite_JSON")))


def result_bytes(result, collector):
    """Retain the collector's already-cached failure evidence without rereads.
    The complete original failure/result takes priority within the same128KiB.
    """
    encode = lambda value: json.dumps(value, sort_keys=True, separators=(",", ":"), allow_nan=False).encode() + b"\n"
    base = encode(result)
    require(len(base) <= 128 * 1024, "final_worker_report128KiB_reserved_headroom")
    context = getattr(collector, "_diagnostic_failure_context", None)
    if context is None:
        return base
    extra = {"provider_failure_context_omitted": "invalid_or_over8192_bytes"}
    try:
        if type(context) is dict and len(encode(context)) <= 8192:
            extra = {"provider_failure_context": context}
    except (TypeError, ValueError, RecursionError):
        pass
    extended = encode({**result, **extra})
    if len(extended) <= 128 * 1024:
        return extended
    omitted = encode({**result, "provider_failure_context_omitted": "worker_report128KiB"})
    return omitted if len(omitted) <= 128 * 1024 else base


def run():
    require(os.name == "posix" and os.geteuid() != 0 and sys.flags.isolated
            and sys.flags.no_site and sys.flags.dont_write_bytecode,
            "nonroot_Linux_isolated_no_site_no_bytecode_route")
    require(len(sys.argv) == 4 and sys.argv[1] == "--execute-approved-origin",
            "explicit_ROOT_admitted_entry_only")
    manifest_path, admission_path = map(Path, sys.argv[2:])
    raw, raw_admission = read(manifest_path, 65536), read(admission_path, 16384)
    manifest, admission = decode(raw), decode(raw_admission)
    scope = hashlib.sha256(raw).hexdigest()
    require(type(manifest) is dict and manifest.get("schema") == "ironleaf-origin-whole-worker-v1"
            and manifest.get("resource_profile") == PROFILE
            and manifest.get("comparison_domain_sha256") == DOMAIN_SHA,
            "frozen_whole_worker_manifest")
    fields = {"schema", "source_manifest_sha256", "human_record_sha256", "human_eula_acceptance",
              "human_run_consent", "expires_utc_epoch", "resource_profile", "comparison_domain_sha256"}
    require(type(admission) is dict and set(admission) == fields
            and admission["schema"] == "ironleaf-ROOT-approved-origin-run-v1"
            and admission["source_manifest_sha256"] == scope and admission["resource_profile"] == PROFILE
            and admission["comparison_domain_sha256"] == DOMAIN_SHA
            and admission["human_eula_acceptance"] is True and admission["human_run_consent"] is True,
            "current_source_bound_human_approval_required")
    require(type(admission["expires_utc_epoch"]) is int
            and time.time() + 300 <= admission["expires_utc_epoch"], "approved_window_remaining")
    human_sha = admission["human_record_sha256"]
    require(type(human_sha) is str and len(human_sha) == 64 and human_sha != "0" * 64
            and all(c in "0123456789abcdef" for c in human_sha), "actual_human_authority_record_pin")
    source_root, sources, paths, total = manifest_path.parent, {}, [], 0
    rows = manifest.get("files")
    require(type(rows) is list and 1 <= len(rows) <= 64, "finite_source_manifest")
    for row in rows:
        require(type(row) is dict and set(row) == {"path", "bytes", "sha256"}, "source_row_shape")
        name = row["path"]
        require(type(name) is str and name and not name.startswith("/") and "\\" not in name
                and all(part not in ("", ".", "..") for part in name.split("/"))
                and name not in sources, "unique_owned_source_path")
        require(type(row["bytes"]) is int and 0 < row["bytes"] <= 65536, "source_module_cap")
        path = source_root.joinpath(*name.split("/"))
        data = read(path, 65536)
        total += len(data)
        require(total <= 2 * 1024 * 1024 and len(data) == row["bytes"]
                and hashlib.sha256(data).hexdigest() == row["sha256"], "exact_source_bytes_and_total_cap")
        sources[name], paths = data.decode("utf-8"), [*paths, path]
    require("run_worker.py" in sources
            and hashlib.sha256(read(Path(__file__).absolute(), 65536)).hexdigest()
            == hashlib.sha256(sources["run_worker.py"].encode()).hexdigest(), "executed_entry_source_pin")
    require(hashlib.sha256(sources["comparison/ONE_ORIGIN_DOMAIN.json"].encode()).hexdigest() == DOMAIN_SHA,
            "frozen_before_capture_full_origin_domain")
    for name, path in MODULES:
        require(name not in sys.modules and path in sources, "exact_own_module_loading")
        module = types.ModuleType(name)
        module.__file__ = str(source_root / path)
        sys.modules[name] = module
        exec(compile(sources[path], module.__file__, "exec"), module.__dict__)

    profile = sys.modules["capture_profile"]
    contract, producer = sys.modules["profile_contract"], sys.modules["host_python_collector"]
    engine_module, controller_module = sys.modules["capture_engine"], sys.modules["capture_controller"]
    callbacks_module, clock_module = sys.modules["worker_callbacks"], sys.modules["worker_watchdog"]
    token = os.urandom(16).hex()
    identity = profile.Identity(token, scope, os.geteuid(), os.getegid())
    root = source_root / ("run-" + token)
    root.mkdir(mode=0o700)
    ordinary(root, directory=True)
    config = root / "docker-config"
    config.mkdir(mode=0o700)
    watchdog = clock_module.AbsoluteWatchdog(STARTED)
    log, engine, controller, image_id, collector = None, None, None, None, None
    image_attempted, report, failure, cleanup_errors = False, None, None, []
    bindings = None
    try:
        watchdog.begin_collection()
        collector = producer.HostPythonCollector(sys.modules["elf_inventory"].parse_elf_reader,
            started_monotonic=STARTED,
            relocatable_parser=sys.modules["elf_inventory"].parse_relocatable_data_reader)
        tool = collector.inspect_docker_tool()
        # Exact import list is independently AST-normalized in this frozen plan;
        # it excludes only separately pinned own modules and future directives.
        spec = contract.make_spec(hashlib.sha256(sources["run_worker.py"].encode()).hexdigest(),
                                  manifest["required_imports"])
        initial = collector.inspect_python(spec)
        plan = contract.live_mount_plan(initial, spec, provider_bind_budget=256)
        initial_binds = [[row["source"], row["destination"]] for row in plan["mounts"]]
        log = engine_module.Log(root / "events.jsonl")
        engine = engine_module.Docker(log, STARTED, tool, config)
        directories = {source_root}
        for path in paths:
            parent = path.parent
            while parent != source_root:
                require(source_root in parent.parents, "source_directory_containment")
                directories.add(parent)
                parent = parent.parent
        owned_source_paths = [*sorted(directories), manifest_path, admission_path, *paths]
        bindings = callbacks_module.Bindings(sources=sources, identity=identity, collector=collector,
            provider_contract=contract, spec=spec, initial_profile=initial, initial_binds=initial_binds,
            guard=watchdog, watchdog_handler=watchdog.handler, admission=admission, owned_root=root,
            work_end=engine.work_end, control_source_paths=owned_source_paths)
        allocated = bindings.accounting({"deadline": engine.work_end})["control_file_allocated_bytes"]
        # Worst allowed image charge before the first Docker mutation. All later
        # object mutations are journaled and re-accounted by the controller.
        sys.modules["control_accounting"].charge(control_file_allocated_bytes=allocated,
            image_size=profile.MIB, container_size_rw=[], create_argv_bytes=[],
            inspect_response_bytes=[], mountpoint_nodes=[])
        tag = identity.name("image") + ":owned"
        query = ["image", "inspect", "--format", profile.IMAGE_PROJECTION, tag]
        callbacks_module.classify_absence("image", tag, engine.call(query, response_cap=262144))
        image_attempted = True
        imported = engine.call(profile.empty_image_import_args(identity), input_bytes=profile.EMPTY_TAR,
                               seconds=10, response_cap=262144)
        require(imported["exit_code"] == 0 and not imported["stderr"], "original_empty_image_import_result")
        require(len(imported["stdout"]) == 72 and imported["stdout"].endswith(b"\n"),
                "exact_imported_image_ID_frame")
        image_id = imported["stdout"][:-1].decode("ascii")
        require(len(image_id) == 71 and image_id.startswith("sha256:")
                and all(c in "0123456789abcdef" for c in image_id[7:]), "actual_imported_image_ID")
        image = engine_module.one_json(engine.call(
            ["image", "inspect", "--format", profile.IMAGE_PROJECTION, image_id], response_cap=262144))
        require(profile.validate_empty_image(identity, image) == image_id, "verified_original_empty_image")
        callbacks = controller_module.Callbacks(**{
            name: getattr(bindings, name) for name in controller_module.Callbacks.__dataclass_fields__})
        controller = controller_module.Controller(engine, identity, image, image_owned=True,
            callbacks=callbacks, export_tar=root / "origin-export.tar")
        report = controller.run()
    except BaseException as error:
        failure = {"type": type(error).__name__, "reason": str(error)[:4096]}
    finally:
        # Controller owns its entire object journal; do not retry its cleanup.
        def attempt(label, action):
            try:
                return action()
            except BaseException as error:
                cleanup_errors.append({"step": label, "type": type(error).__name__,
                                       "reason": str(error)[:1024]})
        attempt("restore_original_worker_deadline", watchdog.finish_collection)
        if engine is not None and controller is None:
            attempt("registered_initial_child_cleanup", engine.cleanup_children)
            # If import/constructor failed, only this one owned image can exist.
            # Recover exact tag once; no repeat import, pull, broad listing/prune.
            def initial_image_cleanup():
                found = engine.call(["image", "inspect", "--format", profile.IMAGE_PROJECTION,
                                     identity.name("image") + ":owned"], cleanup=True, response_cap=262144)
                if found["exit_code"] == 0:
                    value = engine_module.one_json(found)
                    exact = profile.validate_empty_image(identity, value)
                    removed = engine.call(["image", "rm", exact], cleanup=True, response_cap=262144)
                    require(removed["exit_code"] == 0 and not removed["stderr"], "owned_initial_image_cleanup")
                    for reference in (exact, identity.name("image") + ":owned"):
                        callbacks_module.classify_absence("image", reference, engine.call(
                            ["image", "inspect", "--format", profile.IMAGE_PROJECTION, reference],
                            cleanup=True, response_cap=262144))
                else:
                    callbacks_module.classify_absence("image", identity.name("image") + ":owned", found)
            if image_attempted:
                attempt("owned_initial_image_cleanup", initial_image_cleanup)
        if log is not None:
            attempt("run_log_close", log.close)
        def final_source_bookends():
            for row in rows:
                data = read(source_root.joinpath(*row["path"].split("/")), 65536,
                            deadline=STARTED + 300)
                require(len(data) == row["bytes"] and hashlib.sha256(data).hexdigest() == row["sha256"],
                        "final_source_bytes_changed")
            require(read(manifest_path, 65536, deadline=STARTED + 300) == raw
                    and read(admission_path, 16384, deadline=STARTED + 300) == raw_admission,
                    "final_source_admission_changed")
        attempt("final_source_bookends", final_source_bookends)
        result = {"schema": "ironleaf-origin-worker-result-v1", "source_scope": scope,
                  "source_manifest_sha256": scope, "ROOT_admission_sha256": hashlib.sha256(raw_admission).hexdigest(),
                  "run_token": token, "started_monotonic": STARTED, "ended_monotonic": time.monotonic(),
                  "failure": failure, "cleanup_errors": cleanup_errors, "controller": report,
                  "passed": failure is None and not cleanup_errors and report is not None and report.get("passed") is True,
                  "genuine_comparisons": 0, "vanilla_parity": False}
        data = result_bytes(result, collector)
        with (root / "worker-result.json").open("xb") as sink:
            require(sink.write(data) == len(data), "final_worker_report_write")
        watchdog.close()
    print(json.dumps({"passed": result["passed"], "result": str(root / "worker-result.json"),
                      "genuine_comparisons": 0}))
    return 0 if result["passed"] else 1


if __name__ == "__main__":
    raise SystemExit(run())
