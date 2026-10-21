"""Original selected actual-inspect contract, not origin authentication or runtime.
No Docker/host operation is performed here. Caller retains raw query hash/bytes.
"""
from capture_profile import LABEL, MIB, JRE_SUBPATH, CAPTURE_MEMORY_MIB, require

LIMITS = {"stage-full": (200000, 2304, 64), "stage-idle": (100000, 512, 2),
          "capture-overlap": (100000, CAPTURE_MEMORY_MIB, 62),
          "capture-full": (200000, CAPTURE_MEMORY_MIB, 64)}


def validate(identity, kind, image_id, python_command, readonly_binds, actual, phase, *, running):
    require(phase in LIMITS and phase.startswith(kind + "-"), "fixed_phase_kind")
    require(type(actual) is dict and isinstance(actual.get("Id"), str)
            and len(actual["Id"]) == 64 and all(c in "0123456789abcdef" for c in actual["Id"]),
            "exact_container_ID_shape")
    host, config, state = (actual.get(name, {}) for name in ("HostConfig", "Config", "State"))
    require(actual.get("Name") == "/" + identity.name(kind)
            and actual.get("Image") == image_id
            and config.get("Labels") == identity.labels(kind), "actual_container_ownership")
    require(config.get("Image") == image_id and config.get("Cmd") == python_command
            and not config.get("Entrypoint") and not config.get("Healthcheck")
            and config.get("User") == str(identity.uid) + ":" + str(identity.gid)
            and config.get("Hostname") == "localhost" and config.get("WorkingDir") == "/"
            and config.get("OpenStdin") is True and config.get("Tty") is False
            and config.get("StdinOnce") is False, "actual_container_command")
    require(host.get("ReadonlyRootfs") is True and host.get("Privileged") is False
            and host.get("NetworkMode") == "none" and host.get("IpcMode") == "none"
            and host.get("ShmSize") == 4096
            and host.get("CgroupnsMode") == "private" and host.get("PidMode") == ""
            and host.get("UsernsMode") == "" and host.get("UTSMode") == ""
            and not host.get("CapAdd") and host.get("CapDrop") == ["ALL"]
            and host.get("SecurityOpt") == ["no-new-privileges"]
            and not host.get("Devices") and not host.get("DeviceRequests")
            and not host.get("DeviceCgroupRules") and not host.get("GroupAdd")
            and not host.get("VolumesFrom") and not host.get("Links")
            and not host.get("PortBindings") and not host.get("PublishAllPorts")
            and not host.get("AutoRemove") and not host.get("Binds")
            and host.get("LogConfig", {}).get("Type") == "none"
            and not host.get("LogConfig", {}).get("Config")
            and host.get("RestartPolicy", {}).get("Name") == "no", "actual_container_security")
    cpu, memory_mib, pids = LIMITS[phase]
    require(host.get("CpuPeriod") == 100000 and host.get("CpuQuota") == cpu
            and host.get("Memory") == memory_mib * MIB and host.get("MemorySwap") == memory_mib * MIB
            and host.get("PidsLimit") == pids and not host.get("OomKillDisable"),
            "actual_configured_resource_limits")
    raw_limits = host.get("Ulimits", [])
    require(type(raw_limits) is list and len(raw_limits) == 2
            and all(type(value) is dict and set(value) == {"Name", "Soft", "Hard"}
                    for value in raw_limits)
            and len({value["Name"] for value in raw_limits}) == 2, "actual_unique_file_core_limits")
    limits = {value["Name"]: (value["Soft"], value["Hard"]) for value in raw_limits}
    require(limits == {"nofile": (128, 128), "core": (0, 0)}, "actual_file_core_limits")
    require(state.get("Running") is running and state.get("Paused") is False
            and state.get("Restarting") is False and state.get("OOMKilled") is False
            and not state.get("Error"), "actual_container_state")
    require(not actual.get("NetworkSettings", {}).get("Ports"), "actual_no_published_ports")
    expected_binds = {destination: source for source, destination in readonly_binds}
    volumes = ({"/staging/" + name: (identity.name(name), True, "") for name in ("archive", "runtime", "jar")}
               if kind == "stage" else {
                   "/reference-jdk": (identity.name("runtime"), False, JRE_SUBPATH),
                   "/reference-artifact": (identity.name("jar"), False, ""),
                   "/world": (identity.name("world"), True, "")})
    tmpfs = {"/dev/mqueue": "ro,noexec,nosuid,nodev,size=4096,mode=000,uid=0,gid=0"}
    if kind == "capture":
        for path, size, execution in (("/tmp", 16, "exec"), ("/exports", 16, "noexec")):
            tmpfs[path] = (f"rw,{execution},nosuid,nodev,size={size * MIB},mode=0700,"
                           f"uid={identity.uid},gid={identity.gid}")
    require(host.get("Tmpfs") == tmpfs, "actual_fixed_tmpfs_options")
    seen = set()
    for mount in host.get("Mounts", []):
        destination = mount.get("Target")
        require(destination not in seen, "duplicate_actual_mount_target")
        seen.add(destination)
        if destination in expected_binds:
            require(mount.get("Type") == "bind" and mount.get("Source") == expected_binds[destination]
                    and mount.get("ReadOnly") is True
                    and mount.get("BindOptions", {}).get("NonRecursive") is True
                    and mount.get("BindOptions", {}).get("Propagation") == "rprivate",
                    "actual_qualified_readonly_bind")
        elif destination in volumes:
            name, writable, subpath = volumes[destination]
            options = mount.get("VolumeOptions", {})
            require(mount.get("Type") == "volume" and mount.get("Source") == name
                    and mount.get("ReadOnly", False) is (not writable)
                    and options.get("NoCopy") is True
                    and options.get("Subpath", "") == subpath,
                    "actual_owned_volume_mount")
        else:
            require(False, "unexamined_HostConfig_mount")
    require(seen == set(expected_binds) | set(volumes), "complete_exact_HostConfig_mount_list")
    observed = set()
    for mount in actual.get("Mounts", []):
        destination = mount.get("Destination")
        require(destination not in observed, "duplicate_observed_mount")
        observed.add(destination)
        if destination in expected_binds:
            require(mount.get("Type") == "bind" and mount.get("Source") == expected_binds[destination]
                    and mount.get("RW") is False and mount.get("Propagation") == "rprivate",
                    "observed_readonly_provider_mount")
        elif destination in volumes:
            name, writable, subpath = volumes[destination]
            require(mount.get("Type") == "volume" and mount.get("Name") == name
                    and mount.get("Driver") == "local" and mount.get("RW") is writable
                    and mount.get("Propagation") in ("", "rprivate"), "observed_owned_volume")
        else:
            require(destination in tmpfs and mount.get("Type") == "tmpfs", "unexamined_observed_mount")
    require((set(expected_binds) | set(volumes)).issubset(observed), "missing_observed_mount")
    return {"container_id": actual["Id"], "phase": phase, "running": running,
            "labels": identity.labels(kind), "configured_CPU_quota": cpu,
            "configured_memory_bytes": memory_mib * MIB, "configured_PIDs": pids,
            "all_selected_inspect_guards_pass": True,
            "runtime_mount_capacity_and_cgroup_enforcement_proved": False}
