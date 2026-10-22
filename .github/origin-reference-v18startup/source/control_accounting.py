"""ROOT-selected conservative charge for exact owned objects, no Docker-root walk.
This is an upper-bound reservation for configured metadata, not a claim about
measured global daemon storage. Reserve16MiB remains separate and unused.
"""
from capture_profile import MIB, PARTITION, require


def charge(*, control_file_allocated_bytes, image_size, container_size_rw,
           create_argv_bytes, inspect_response_bytes, mountpoint_nodes):
    require(type(control_file_allocated_bytes) is int and control_file_allocated_bytes >= 0,
            "actual_owned_control_allocated_bytes")
    require(type(image_size) is int and 0 <= image_size <= MIB,
            "actual_owned_empty_image_size")
    require(type(container_size_rw) is list and len(container_size_rw) <= 2
            and all(type(value) is int and value >= 0 for value in container_size_rw),
            "actual_owned_container_SizeRw")
    for rows, bound, label in ((create_argv_bytes, 262144, "create_argv"),
                               (inspect_response_bytes, 262144, "inspect_response"),
                               (mountpoint_nodes, 128, "mountpoint_nodes")):
        require(type(rows) is list and len(rows) <= 2
                and all(type(value) is int and 0 <= value <= bound for value in rows),
                "finite_" + label + "_reserve_basis")
    reservations = {"owned_control_file_allocated_bytes": control_file_allocated_bytes,
                    "original_empty_TAR": 10240, "actual_empty_image_Size": image_size,
                    "actual_owned_containers_SizeRw": sum(container_size_rw),
                    "two_container_configuration_mountpoint_reserve": 4 * MIB,
                    "four_volume_metadata_reserve": 4 * 65536,
                    "owned_image_metadata_reserve": 131072,
                    "two_shm_two_mqueue_reserved_capacities": 16384}
    total = sum(reservations.values())
    require(total <= PARTITION["control"] * MIB, "control8MiB_conservative_charge_exceeded")
    configured_partition = sum(PARTITION.values()) * MIB
    require(configured_partition == 512 * MIB, "unchanged512MiB_partition")
    return {"schema": "ironleaf-owned-control-conservative-charge-v1",
            "reservations": reservations, "control_charged_bytes": total,
            "control_cap_bytes": 8 * MIB, "overall_configured_cap_bytes": configured_partition,
            "reserve16MiB_used": False, "new_provider_payload_copies": False,
            "global_daemon_physical_usage_measured": False,
            "basis": {"create_argv_bytes": create_argv_bytes,
                      "inspect_response_bytes": inspect_response_bytes,
                      "mountpoint_nodes": mountpoint_nodes}}
