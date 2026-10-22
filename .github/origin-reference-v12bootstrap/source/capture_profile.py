"""Original finite Docker profile and handoff state contract; no I/O at import.

This source does not invoke Docker, download, launch a runtime or grant consent.
The owner must bind the executor/provider/capsules and admit a complete worker.
"""
from dataclasses import dataclass
import hashlib
import re

MIB = 1024 * 1024
LABEL = "io.ironleaf.origin-capture"
MEMORY = 2304 * MIB
# Shared staged tmpfs pages can retain charges in the offline stage memcg.
# Never assume a read-only capture mapping transfers those charges.
OFFLINE_STAGE_RESERVE_MIB = 512
CAPTURE_MEMORY_MIB = 1792
EMPTY_TAR = bytes(10240)
EMPTY_DIFF_ID = "sha256:" + hashlib.sha256(EMPTY_TAR).hexdigest()
CACHED_IMAGE_ID = "sha256:ce3ff9524414289fc922d9d5dc1de87abc77a39ff2ff5007435839f2af1d7569"
CACHED_REPO_DIGEST = "python@sha256:70729b46c69b4f1e97c4822c1af3df53a1476cf5ddc6c087c0c10bc3a5678c2f"
JRE_SUBPATH = "jdk-25.0.4.1+1-jre"
PARTITION = {"archive": 64, "runtime": 192, "jar": 64, "world": 112,
             "native_tmp": 16, "export": 16, "host_tar": 16, "run_log": 8,
             "control": 8, "reserve": 16}
# Two possible live containers: charge both 4KiB IPC masks and conservative
# 4KiB shm capacities to the existing control slot, even though ipc=none omits shm.
CONTROL_FILES_CAP = 8 * MIB - 4 * 4096
IMAGE_PROJECTION = ('{"Id":{{json .Id}},"RepoDigests":{{json .RepoDigests}},'
                    '"Os":{{json .Os}},"Architecture":{{json .Architecture}},'
                    '"Size":{{json .Size}},"RootFS":{{json .RootFS}},"Config":{{json .Config}}}')
EMPTY_ENVIRONMENT = ("JAVA_TOOL_OPTIONS", "JDK_JAVA_OPTIONS", "_JAVA_OPTIONS", "CLASSPATH",
    "LD_PRELOAD", "LD_LIBRARY_PATH", "PYTHONPATH", "PYTHONHOME", "PYTHONUSERBASE")
EMPTY_ENVIRONMENT += tuple(prefix + suffix for prefix in ("HTTP", "HTTPS", "ALL", "NO", "FTP")
                           for suffix in ("_PROXY", "_proxy"))
EMPTY_ENVIRONMENT += tuple(value.lower() for value in EMPTY_ENVIRONMENT if value.endswith("_PROXY"))


class Refused(RuntimeError):
    pass


def require(condition, reason):
    if not condition:
        raise Refused(reason)


@dataclass(frozen=True)
class Identity:
    token: str
    source_scope: str
    uid: int
    gid: int

    def __post_init__(self):
        require(re.fullmatch(r"[0-9a-f]{32}", self.token) is not None, "fresh_token_shape")
        require(re.fullmatch(r"[0-9a-f]{64}", self.source_scope) is not None, "source_scope_shape")
        require(type(self.uid) is int and type(self.gid) is int
                and 0 < self.uid < 65536 and 0 < self.gid < 65536, "nonroot_current_identity")

    def name(self, kind):
        require(kind in ("stage", "capture", "image", "archive", "runtime", "jar", "world"),
                "fixed_owned_resource_kind")
        return "ironleaf-origin-" + self.token + "-" + kind

    def labels(self, kind):
        return {LABEL: self.token, LABEL + ".scope": self.source_scope, LABEL + ".kind": kind}


def cached_image_inspect_args():
    """One exact metadata-only optional preflight. Cache miss never pulls."""
    return ["image", "inspect", "--format", IMAGE_PROJECTION, CACHED_IMAGE_ID]


def validate_cached_image(image):
    require(image.get("Id") == CACHED_IMAGE_ID and CACHED_REPO_DIGEST in (image.get("RepoDigests") or [])
            and image.get("Os") == "linux" and image.get("Architecture") == "amd64"
            and not any(image.get("Config", {}).get(key) for key in
                        ("Volumes", "Entrypoint", "Healthcheck", "OnBuild", "ExposedPorts")),
            "exact_cached_image_identity")
    return CACHED_IMAGE_ID


def empty_image_import_args(identity):
    args = ["image", "import", "--platform=linux/amd64", "--message=Ironleaf original empty rootfs"]
    for key, value in identity.labels("image").items():
        args += ["--change", "LABEL " + key + "=" + value]
    return [*args, "-", identity.name("image") + ":owned"]


def validate_empty_image(identity, image):
    config = image.get("Config") or {}
    require(re.fullmatch(r"sha256:[0-9a-f]{64}", image.get("Id", "")) is not None,
            "owned_empty_image_ID")
    require(image.get("Os") == "linux" and image.get("Architecture") == "amd64"
            and image.get("RootFS", {}).get("Type") == "layers"
            and image.get("RootFS", {}).get("Layers") == [EMPTY_DIFF_ID]
            and config.get("Labels") == identity.labels("image"), "owned_empty_image_provenance")
    require(not any(config.get(key) for key in ("Cmd", "Entrypoint", "Env", "Volumes", "OnBuild",
                                               "ExposedPorts", "Healthcheck", "User", "WorkingDir")),
            "unexpected_empty_image_configuration")
    require(type(image.get("Size")) is int and 0 <= image["Size"] <= MIB,
            "new_image_charged_control_cap")
    return image["Id"]


def volume_options(identity, kind):
    require(kind in ("archive", "runtime", "jar", "world"), "fixed_volume_kind")
    execution = "exec" if kind == "runtime" else "noexec"
    return {"type": "tmpfs", "device": "tmpfs",
            "o": (f"size={PARTITION[kind] * MIB},uid={identity.uid},gid={identity.gid},"
                  f"mode=0700,nodev,nosuid,{execution}")}


def volume_create_args(identity, kind):
    args = ["volume", "create", "--driver=local"]
    for key, value in identity.labels(kind).items():
        args += ["--label", key + "=" + value]
    for key, value in volume_options(identity, kind).items():
        args += ["--opt", key + "=" + value]
    return [*args, identity.name(kind)]


def validate_volume(identity, kind, value):
    require(value.get("Name") == identity.name(kind) and value.get("Driver") == "local"
            and value.get("Scope") == "local" and value.get("Labels") == identity.labels(kind)
            and value.get("Options") == volume_options(identity, kind), "owned_bounded_volume_identity")


def resource_args(cpu_micros, memory_mib, pids):
    return ["--cpu-period=100000", "--cpu-quota=" + str(cpu_micros),
            "--memory=" + str(memory_mib * MIB), "--memory-swap=" + str(memory_mib * MIB),
            "--pids-limit=" + str(pids)]


def resource_update_args(container_id, phase):
    require(re.fullmatch(r"[0-9a-f]{64}", container_id) is not None, "exact_container_ID")
    require(phase in ("stage-idle", "capture-full"), "fixed_resource_transition")
    limits = (100000, 512, 2) if phase == "stage-idle" else (200000, CAPTURE_MEMORY_MIB, 64)
    return ["container", "update", *resource_args(*limits), container_id]


def create_args(identity, kind, image_id, python_command, readonly_binds):
    """Caller supplies only a separately reviewed exact Python provider and capsule.
    Bind rows are source,destination from its sealed fully qualified manifest.
    This function does not qualify their bytes/closure or execute a container.
    """
    require(kind in ("stage", "capture"), "fixed_container_kind")
    require(re.fullmatch(r"sha256:[0-9a-f]{64}", image_id) is not None, "immutable_image_ID")
    require(isinstance(python_command, list) and len(python_command) == 6
            and python_command[:5] == ["/usr/bin/python3.12", "-I", "-S", "-B", "-c"]
            and isinstance(python_command[5], str) and len(python_command[5].encode()) <= 96 * 1024,
            "fixed_python_capsule_route")
    require(len(readonly_binds) <= 256, "provider_bind_count")
    mountpoints = {destination for _, destination in readonly_binds}
    mountpoints.update(("/staging/archive", "/staging/runtime", "/staging/jar") if kind == "stage"
                       else ("/reference-jdk", "/reference-artifact", "/world", "/tmp", "/exports"))
    mountpoints.add("/dev/mqueue")
    nodes = set()
    for destination in mountpoints:
        parts = destination.split("/")[1:]
        nodes.update("/" + "/".join(parts[:index]) for index in range(1, len(parts) + 1))
    require(len(nodes) <= 128, "finite_mountpoint_metadata_reserve")
    args = ["container", "create", "--pull=never", "--name=" + identity.name(kind),
            "--hostname=localhost", "--workdir=/", "--restart=no", "--stop-signal=SIGTERM",
            "--read-only", "--network=none", "--ipc=none", "--shm-size=4096", "--cgroupns=private",
            "--cap-drop=ALL", "--security-opt=no-new-privileges", "--user=" + str(identity.uid) + ":" + str(identity.gid),
            "--ulimit=nofile=128:128", "--ulimit=core=0:0", "--stop-timeout=2", "--log-driver=none", "--interactive"]
    args += (resource_args(200000, 2304, 64) if kind == "stage"
             else resource_args(100000, CAPTURE_MEMORY_MIB, 62))
    for key, value in identity.labels(kind).items():
        args += ["--label", key + "=" + value]
    for key in sorted(set(EMPTY_ENVIRONMENT)):
        args += ["--env", key + "="]
    destinations = set()
    for source, destination in readonly_binds:
        require(re.fullmatch(r"/[A-Za-z0-9_./+\-]{1,511}", source) is not None
                and re.fullmatch(r"/[A-Za-z0-9_./+\-]{1,511}", destination) is not None
                and ".." not in source.split("/") and ".." not in destination.split("/")
                and not source.startswith(("/usr/lib/jvm", "/usr/local/bin"))
                and destination not in destinations, "qualified_provider_mount_shape")
        destinations.add(destination)
        args += ["--mount", f"type=bind,src={source},dst={destination},readonly,bind-nonrecursive,bind-propagation=rprivate"]
    if kind == "stage":
        for volume in ("archive", "runtime", "jar"):
            args += ["--mount", f"type=volume,src={identity.name(volume)},dst=/staging/{volume},volume-nocopy"]
    else:
        args += ["--mount", f"type=volume,src={identity.name('runtime')},dst=/reference-jdk,readonly,volume-nocopy,volume-subpath={JRE_SUBPATH}"]
        args += ["--mount", f"type=volume,src={identity.name('jar')},dst=/reference-artifact,readonly,volume-nocopy"]
        args += ["--mount", f"type=volume,src={identity.name('world')},dst=/world,volume-nocopy"]
        for destination, size, execution in (("/tmp", 16, "exec"), ("/exports", 16, "noexec")):
            args += ["--tmpfs", f"{destination}:rw,{execution},nosuid,nodev,size={size * MIB},mode=0700,uid={identity.uid},gid={identity.gid}"]
    args += ["--tmpfs", "/dev/mqueue:ro,noexec,nosuid,nodev,size=4096,mode=000,uid=0,gid=0"]
    return [*args, image_id, *python_command]


class Handoff:
    """No external actions: host controller must supply actual attested transitions.
    A newly created name is not ownership proof; all IDs/labels/options are checked
    separately before an action. No Java admission occurs while stage is alive.
    """
    def __init__(self):
        self.phase = "fresh"

    def advance(self, evidence):
        wanted, following = {
            "fresh": ("stage-artifacts-and-idle-verified", "staged"),
            "staged": ("stage-reduced-limits-inspected", "stage-reduced"),
            "stage-reduced": ("capture-blocked-readonly-mounts-inspected", "overlap"),
            "overlap": ("stage-exited-reaped-removed-absence-verified", "stage-absent"),
            "stage-absent": ("capture-full-limits-inspected", "admissible"),
            "admissible": ("one-source-bound-consent-sent", "admitted"),
            "admitted": ("java-exit0-all-writers-reaped-private-pids-quiescent", "quiescent"),
            "quiescent": ("bounded-export-hash-copied-and-acknowledged", "exported"),
            "exported": ("capture-reaped-removed-absence-verified", "capture-absent"),
            "capture-absent": ("owned-volumes-and-image-cleanup-absence-verified", "complete"),
        }.get(self.phase, (None, None))
        require(evidence == wanted and wanted is not None, "generation_operation_order")
        self.phase = following
        return following
