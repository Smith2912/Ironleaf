"""Cross-language fixture verification, not reference or acceptance evidence.

Run only in the Ironleaf coordination workspace: this imports the retained
synthetic v2 Python parser and its synthetic test-fixture builder. It reads no
Minecraft data and writes no files. Rust tests consume the adjacent fixed text;
this script verifies that those exact fields come from the actual Python parser.
"""
import copy
import importlib.util
from pathlib import Path
import sys

HERE = Path(__file__).resolve().parent
WORKSPACE = HERE.parents[4]
SCHEMA = WORKSPACE / "rewrite-team-20261025/alpha-20261101/effective-receipt-schema-v2"
sys.path.insert(0, str(SCHEMA))
spec = importlib.util.spec_from_file_location("synthetic_v2_fixture", SCHEMA / "test_receipt_v2.py")
module = importlib.util.module_from_spec(spec)
spec.loader.exec_module(module)


def parse(doc, expected, policy):
    return module.parser.parse_child_v2(module.raw(doc), expected, module.raw(policy))


def main():
    doc, expected, policy = module.fixture()
    module.direct(doc)
    tool = doc["observation"]["tools"][0]
    direct = tool["rules"][0]
    tag = copy.deepcopy(direct)
    tag["selector"] = {"kind": "tag", "status": "observed", "key": "synthetic:test"}
    tag["speed"] = {"status": "present", "value": "40000000"}
    tag["correct_for_drops"] = {"status": "absent"}
    for row in tag["memberships"]:
        row["member"] = row["role"] == "log"
    tool["rules"] = [tag, direct]
    tool["results"][1]["speed_bits"] = "40000000"
    doc["observation"]["component_catalogue"][5]["components"][1]["value"]["value"] = copy.deepcopy(tool)
    result = parse(doc, expected, policy)
    assert result["qualification"] == "NONQUALIFYING"
    claim = result["claim"]
    assert claim["activation_eligible"] is False
    obs = claim["observation"]
    tool = obs["tools"][0]
    target = obs["target"]["observed"]
    lines = ["target|{}/{}/{}".format(target["version"], target["protocol"], target["data_version"]),
             "role|" + tool["role"],
             "item_key|" + obs["items"][5]["identity"]["key"], "default_speed_bits|" + tool["default_speed_bits"],
             "damage_per_block|" + str(tool["damage_per_block"]),
             "creative|" + str(tool["can_destroy_blocks_in_creative"]).lower()]
    for row in obs["blocks"]:
        identity = row["identity"]
        lines.append(f"selected|{row['role']}|{identity['key']}|{identity['id']}")
    for index, rule in enumerate(tool["rules"]):
        selector = rule["selector"]
        if selector["kind"] == "tag":
            lines.append(f"rule|{index}|tag|{selector['status']}|{selector['key']}")
        else:
            assert selector["kind"] == "direct" and selector["tag"] == {"status": "absent"}
            lines.append(f"rule|{index}|direct|{selector['status']}|absent")
            prov = selector["provenance"]
            lines.append("provenance|{}|{}|{}|{}|{}|{}".format(index, prov["type"], prov["registry"],
                prov["boundary"], prov["enumeration"], prov["reference_inner_sha256"]))
            for entry in selector["entries"]:
                lines.append("entry|{}|{}|{}|{}|{}|{}|{}".format(index, entry["holder"], entry["binding"], entry["key"],
                    entry["id"], entry["reverse_key"], entry["reverse_id"]))
        for row in rule["memberships"]:
            lines.append(f"membership|{index}|{row['role']}|{str(row['member']).lower()}")
        speed = rule["speed"]
        lines.append(f"speed|{index}|{speed['status']}" + ("|" + speed["value"] if speed["status"] == "present" else ""))
        drops = rule["correct_for_drops"]
        lines.append(f"drops|{index}|{drops['status']}" + ("|" + str(drops["value"]).lower() if drops["status"] == "present" else ""))
    for row in tool["results"]:
        lines.append(f"result|{row['role']}|{row['speed_bits']}|{str(row['correct_for_drops']).lower()}")
    observed = "\n".join(lines) + "\n"
    expected_text = (HERE / "synthetic_receipt_v2_direct.txt").read_text(encoding="utf8")
    assert observed == expected_text, "Python parser output differs from fixed Rust fixture"

    for mutate in ("unobserved", "wrong_tag", "wrong_identity"):
        negative = copy.deepcopy(doc)
        chosen_tool = negative["observation"]["tools"][0]
        chosen = chosen_tool["rules"][1]["selector"]
        if mutate == "unobserved": chosen["status"] = "unobserved"
        elif mutate == "wrong_tag": chosen["tag"] = {"status": "present", "value": "synthetic:fake"}
        else:
            chosen["entries"][0]["id"] += 1
            chosen["entries"][0]["reverse_id"] += 1
        negative["observation"]["component_catalogue"][5]["components"][1]["value"]["value"] = copy.deepcopy(chosen_tool)
        try:
            parse(negative, expected, policy)
        except module.parser.ReceiptError:
            continue
        raise AssertionError("synthetic negative accepted: " + mutate)
    print("synthetic Python receipt-v2 fixture matches Rust typed fixture; NONQUALIFYING")


if __name__ == "__main__":
    main()
