"""One finite authenticated transfer of pinned ORIGINAL control source; no runtime."""
import base64, hashlib, json, os, re, stat, time, urllib.request
from pathlib import Path

# Filled with immutable reviewed data by ROOT's proposal generator.
CONFIG = {'branch': 'codex/actions-origin-reference-v4data-20261021-01', 'scope': '408278ce421f902802da67ad501fae077577ccb3848f93b738ce342f7e22c02c', 'admission': {'schema': 'ironleaf-ROOT-approved-origin-run-v1', 'source_manifest_sha256': '408278ce421f902802da67ad501fae077577ccb3848f93b738ce342f7e22c02c', 'human_record_sha256': '738900ff08bd700a0eae53feb0ebd172863b5fa28f0eb0354f95914eede8fbac', 'human_eula_acceptance': True, 'human_run_consent': True, 'expires_utc_epoch': 1792641600, 'resource_profile': 'ironleaf-origin-one512MiB-2cpu2304MiB64pids300s-v1', 'comparison_domain_sha256': '4cb86e70341f2c55587a87c00ceb24a7b4e4dc16d0536a5280535d99e33d75d2'}, 'rows': [{'path': 'README.md', 'bytes': 6919, 'sha256': '629d15e254d1ffebedc6b51a9e7993b27426287c38bc03aa2b4b86ffd54cf702', 'blob': 'f9433cc7965ef9841618f9533181834937236563'}, {'path': 'capsule_sources.py', 'bytes': 8181, 'sha256': '9cc8d74738d6b376c25c2a9095b9ab4c1c9adca0194a89735b4e0b4c7448f279', 'blob': '11b8d3ef64c5937ea7628505c69f7cc8d45751c2'}, {'path': 'capture_controller.py', 'bytes': 43884, 'sha256': '32648933e375b05adb7522e81a2072054304aa5f583cb3081dcf6f459afe8483', 'blob': '28e54b7680e88d90ef8db250f25337d42388f36b'}, {'path': 'capture_engine.py', 'bytes': 20432, 'sha256': 'd29b5817960f3d22a6d5957eae4cec2ff5a762e38de5293197eb38a6e97f0f15', 'blob': 'f97744301b4012851c01fbd4116d0933a46a4b7f'}, {'path': 'capture_profile.py', 'bytes': 11753, 'sha256': 'aab01051595246e5177f20237f0324dd77263fd65c470ca78df54ce69766381f', 'blob': 'c98d0f5d78c513acf137e00be23b684ea4628814'}, {'path': 'comparison/ONE_ORIGIN_DOMAIN.json', 'bytes': 2228, 'sha256': '4cb86e70341f2c55587a87c00ceb24a7b4e4dc16d0536a5280535d99e33d75d2', 'blob': 'a57e5cad31ae683089c4b0e4e720aa4910f88e93'}, {'path': 'container_bootstrap.py', 'bytes': 6260, 'sha256': 'e1b4e0d0d3048c92112497920a4804b65b0816d6ae15ac7e0ab46d6c387b341a', 'blob': '8b45769bfcbb4953340ab5e67ac657a95b3a5fba'}, {'path': 'container_checks.py', 'bytes': 7507, 'sha256': 'f8e10bdb12e304a5fdb64fe637da50293bd80d344f1d3a606e802101c17c19da', 'blob': '79fced1d4a18285a7cca94dae47d4b506c9ae233'}, {'path': 'control_accounting.py', 'bytes': 2699, 'sha256': '4e9e959ff67ea8baee93a4b6788034f5f5c8c56c0812c2ca2cb25530dc878128', 'blob': '80490ff53fbf77f668efa23034de5c2e12ccd37f'}, {'path': 'elf_inventory.py', 'bytes': 19050, 'sha256': '1aaa211b205295e46c9c3411cf61aedc72679d99e38ce240b8e8f288df479d2a', 'blob': 'ea1ecab0b2b2eb390a742457c3685578f5cc592f'}, {'path': 'host_sender.py', 'bytes': 3738, 'sha256': '8c90b5ed167719d7fd5f597ffa96a0bd82cc2f4d3dcb902fa4b639d19132484f', 'blob': 'b80a90c9e3d16871e974a2a5cb0da2b09f218818'}, {'path': 'jre_inventory.py', 'bytes': 29040, 'sha256': 'fa354098a692d569b1226cb2a40ca51b8cc55a62738eec410266cd89514f9c4c', 'blob': 'd4e44225dfc8767e4e6d35e2433896ba6d98e689'}, {'path': 'provider-facts/CONSUMER_API.json', 'bytes': 5327, 'sha256': 'e3b52460b28bc3d05b9d413a4cf40c7bb9545c8a66ac9334133c54650ac8da6a', 'blob': 'cae7d6c09d43e218695e4bc745dc72f96dbb5d85'}, {'path': 'provider-facts/CONTAINER_VIEW_MANIFEST.json', 'bytes': 1416, 'sha256': 'c4d7bf1fea26e7ddf7abbce1ac7e9e95965c4a43f03fa60349cf3e14820fc34d', 'blob': 'b7af5eba89b4d1ffdfe959b7d85fe1ee992c5e75'}, {'path': 'provider-facts/ELF_READER_CONTRACT.json', 'bytes': 2762, 'sha256': 'b73536516894c98cb3d10d4137f9fa993f82723819d5e239d7e56321967a0e9e', 'blob': '1adb1f4a08022dde3191122f7ea069b8e3d82a35'}, {'path': 'provider-facts/INTEGRATION_CONTRACT.json', 'bytes': 3264, 'sha256': 'b0931d482f6ffea6b775bb9b84e3388f64ce4cce3a585818596129ff01123868', 'blob': '6292f4c27d98d9d5c4332a390ae19a60b0e51aaf'}, {'path': 'provider-facts/LIVE_BIND_CONTRACT.json', 'bytes': 1702, 'sha256': '27cd6be416a38695720cfbbd034714efaa997ee25144b0a0a61ba8fc1aa15a41', 'blob': '9e74ef0c13fd3e30b334c2ce4ca431957aa32163'}, {'path': 'provider-facts/MANIFEST.json', 'bytes': 4566, 'sha256': '7784bf0d45aebc3d67f5d75f03f8b8c703d06e2d66feff0ab751e19167c73b1c', 'blob': 'a8b715960322ebe73f7f5437b6ea5cdbc83afd35'}, {'path': 'provider-facts/SOURCE_CONTRACT.json', 'bytes': 4404, 'sha256': '62f0eb4171b7494a77b163fa22be3a1fb686883d5c2398a101212f1a618a1b23', 'blob': 'a86ec8e2642c092c19f3d1a225ffb0bceee0cc8d'}, {'path': 'provider/host_python_collector.py', 'bytes': 39298, 'sha256': '1dc55603e52d42952b5b439603cea69017cca062e3b0d34a5abf2f4fa1772357', 'blob': 'd4368bce4f9b0c085df400b90eb0210e12c86b50'}, {'path': 'provider/profile_contract.py', 'bytes': 36642, 'sha256': '2cb8ddd1888490c1e7491414b0c9a41a82dd0ce22e4f36edeb3456e533a975bd', 'blob': '67a5963e169da85abc72eabb2f19f6d33705a1f7'}, {'path': 'provider/provider_view.py', 'bytes': 15029, 'sha256': 'e4747229e6e57831cc15b2f4b258746cf2d85a1af766c8f0af5237d853338ef2', 'blob': '974702afa6ced23457437dd02365e3510cdc08f2'}, {'path': 'reused-v6/acceptance.py', 'bytes': 3573, 'sha256': 'a727c2f9558b74320cac3f3e1c1834d467d3b2a629ecb9cb9992663209fd178f', 'blob': '8900e60daa90f7b30c13e1d7f0f1c97acf0069b9'}, {'path': 'reused-v6/capture_protocol.py', 'bytes': 12891, 'sha256': 'b2c688b88373a9972fa78ffc11d3c38169d6d032880f874e0d71407262e49f57', 'blob': '11fc719d25e46840592d0cceaa92c8941483365d'}, {'path': 'reused-v6/inner_console.py', 'bytes': 19234, 'sha256': '9014a35c67f28ed02d1c12633b385535d23389de7eaf7e776cba263ca45da3af', 'blob': 'b0a2acec849d10f530e4d76fb369bcfdd9ec6b35'}, {'path': 'reused-v6/runtime_probe_v5.py', 'bytes': 12734, 'sha256': '89531f5809225a6e6336be7f558bf9b8381601877444d3b125de7d8e5d0137b6', 'blob': 'f09bfeaff59d89ba3e046fe4a339accbee6b3b7c'}, {'path': 'run_worker.py', 'bytes': 16712, 'sha256': '5df09c6453532638288a2a4e98762d4adc2f923671a8dcc83ae6bd569f546f3d', 'blob': '946cd48f04cd11b500cbc6a15c3861f9f5071a9a'}, {'path': 'runtime_stage.py', 'bytes': 18052, 'sha256': '2022335cbe5c7a02da37ba45c0f2e8474ddfa5b7e4e532fa3fedd0651b8894d8', 'blob': '160fe604f493177b3b401689dc5b7ddf0a7c6e3b'}, {'path': 'runtime_stage_v2.py', 'bytes': 5929, 'sha256': '78105d4f42628538edeb5d140befec227c884ffb1680dbb918341a5b1b04bd2d', 'blob': '169880070e19bb2acda63aae2d27be37a853677d'}, {'path': 'worker_callbacks.py', 'bytes': 17727, 'sha256': '786bcefdead65061449bc0db6ba916e11c464cf49bac53f2e0171730e0292f3d', 'blob': '81323458bdad10bcdfecb03e589919c7b0f43482'}, {'path': 'worker_watchdog.py', 'bytes': 2542, 'sha256': 'a7ecf01c043027fa95fc9e2f3e291f33159451219e95cc34707b5ece2ff09efe', 'blob': '652068ddd981e8a76a9b4a0d09a2d848334f8377'}, {'path': 'SOURCE_MANIFEST.json', 'bytes': 6787, 'sha256': '408278ce421f902802da67ad501fae077577ccb3848f93b738ce342f7e22c02c', 'blob': '717aaf840c91cd4b2bb556bc8cefea020314b9f4'}]}

def require(ok, reason):
    if not ok:
        raise RuntimeError(reason)

def canonical(value):
    return json.dumps(value, sort_keys=True, separators=(",", ":"), allow_nan=False).encode()

def ordinary_directory(path):
    for item in (path, *path.parents):
        value = item.lstat()
        require(stat.S_ISDIR(value.st_mode) and not item.is_symlink()
                and value.st_uid in (0, os.geteuid()) and not value.st_mode & 0o022,
                "unsafe_source_directory_ancestry")

class NoRedirect(urllib.request.HTTPRedirectHandler):
    def redirect_request(self, *unused, **keywords):
        raise RuntimeError("source_API_redirect_refused")

def decode_blob(row, response):
    value = json.loads(response)
    require(type(value) is dict and value.get("sha") == row["blob"]
            and value.get("size") == row["bytes"] and value.get("encoding") == "base64"
            and type(value.get("content")) is str, "source_blob_metadata")
    body = base64.b64decode(value["content"].replace("\n", ""), validate=True)
    require(len(body) == row["bytes"] and hashlib.sha256(body).hexdigest() == row["sha256"]
            and hashlib.sha1(b"blob " + str(len(body)).encode() + b"\0" + body).hexdigest() == row["blob"],
            "source_blob_exact_identity")
    return body

def write_new(root, name, body):
    require(type(name) is str and name and not name.startswith("/") and "\\" not in name
            and all(piece not in ("", ".", "..") for piece in name.split("/")), "source_relative_path")
    path = root.joinpath(*name.split("/"))
    for parent in reversed(path.parents):
        if parent == root or root in parent.parents:
            if not parent.exists():
                parent.mkdir(mode=0o700)
            ordinary_directory(parent)
    fd = os.open(path, os.O_WRONLY | os.O_CREAT | os.O_EXCL | os.O_NOFOLLOW, 0o600)
    with os.fdopen(fd, "wb", buffering=0) as sink:
        require(sink.write(body) == len(body), "source_short_write")
        os.fsync(sink.fileno())
    require(path.read_bytes() == body, "source_write_bookend")

def main():
    started = time.monotonic()
    require(os.name == "posix" and os.geteuid() != 0, "nonroot_Linux_source_stage")
    require(os.environ.get("GITHUB_REPOSITORY") == "Smith2912/Ironleaf"
            and os.environ.get("GITHUB_REF_NAME") == CONFIG["branch"]
            and os.environ.get("GITHUB_RUN_ATTEMPT") == "1", "exact_created_branch_attempt")
    run = os.environ.get("GITHUB_RUN_ID", "")
    require(re.fullmatch(r"[1-9][0-9]{0,19}", run) is not None, "run_identity")
    require(time.time() + 450 < CONFIG["admission"]["expires_utc_epoch"], "remaining_approved_window")
    parent = Path.home()
    ordinary_directory(parent)
    root = parent / ("ironleaf-origin-reference-" + run + "-1")
    root.mkdir(mode=0o700)
    ordinary_directory(root)
    token = os.environ.get("IRONLEAF_SOURCE_TOKEN", "")
    require(bool(token), "private_source_read_token_required")
    opener = urllib.request.build_opener(urllib.request.ProxyHandler({}), NoRedirect())
    rows = CONFIG["rows"]
    require(len(rows) == 32 and len({row["path"] for row in rows}) == 32
            and sum(row["bytes"] for row in rows) == 392282, "exact_32_source_and_manifest_scope")
    for row in rows:
        require(time.monotonic() < started + 90, "source_transfer90s")
        require(0 < row["bytes"] <= 65536 and re.fullmatch(r"[0-9a-f]{40}", row["blob"]), "finite_source_blob")
        url = "https://api.github.com/repos/Smith2912/Ironleaf/git/blobs/" + row["blob"]
        request = urllib.request.Request(url, headers={"Authorization": "Bearer " + token,
            "Accept": "application/vnd.github+json", "X-GitHub-Api-Version": "2022-11-28",
            "User-Agent": "Ironleaf-original-source-stage"})
        cap = row["bytes"] * 2 + 8192
        with opener.open(request, timeout=min(10, max(.01, started + 90 - time.monotonic()))) as response:
            require(response.status == 200 and response.geturl() == url, "exact_private_source_response")
            raw = response.read(cap + 1)
            require(len(raw) <= cap, "source_API_response_cap")
        write_new(root, row["path"], decode_blob(row, raw))
    manifest = (root / "SOURCE_MANIFEST.json").read_bytes()
    require(hashlib.sha256(manifest).hexdigest() == CONFIG["scope"], "whole_worker_source_manifest")
    write_new(root, "ROOT_RUN_ADMISSION.json", canonical(CONFIG["admission"]) + b"\n")
    # The token is step-local and never forwarded as a container environment.
    print(json.dumps({"staged_source_files": 32, "source_bytes": 392282,
                      "scope": CONFIG["scope"], "root": str(root), "runtime_started": False}))

if __name__ == "__main__":
    main()
