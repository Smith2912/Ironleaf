"""One finite authenticated transfer of pinned ORIGINAL control source; no runtime."""
import base64, hashlib, json, os, re, stat, time, urllib.request
from pathlib import Path

# Filled with immutable reviewed data by ROOT's proposal generator.
CONFIG = {'branch': 'codex/actions-origin-reference-v5plt-20261021-01', 'scope': '6c1b42430a2d734809d867f772917290c5dd4a60dd504c102fa8bb152196d9da', 'admission': {'schema': 'ironleaf-ROOT-approved-origin-run-v1', 'source_manifest_sha256': '6c1b42430a2d734809d867f772917290c5dd4a60dd504c102fa8bb152196d9da', 'human_record_sha256': '32fa401eef38cb615e233967e24a2c32b2d5a4524c07839f3c435420efcc1085', 'human_eula_acceptance': True, 'human_run_consent': True, 'expires_utc_epoch': 1792641600, 'resource_profile': 'ironleaf-origin-one512MiB-2cpu2304MiB64pids300s-v1', 'comparison_domain_sha256': '4cb86e70341f2c55587a87c00ceb24a7b4e4dc16d0536a5280535d99e33d75d2'}, 'rows': [{'path': 'README.md', 'bytes': 7471, 'sha256': '8a3e48eed1915805edfc1340f62e7514c4f32c6d78bfc0e6919e69206ae3eb3a', 'blob': '379aa8999c29ac43003107223fb0272d6757bc5c'}, {'path': 'capsule_sources.py', 'bytes': 8181, 'sha256': '9cc8d74738d6b376c25c2a9095b9ab4c1c9adca0194a89735b4e0b4c7448f279', 'blob': '11b8d3ef64c5937ea7628505c69f7cc8d45751c2'}, {'path': 'capture_controller.py', 'bytes': 43884, 'sha256': '32648933e375b05adb7522e81a2072054304aa5f583cb3081dcf6f459afe8483', 'blob': '28e54b7680e88d90ef8db250f25337d42388f36b'}, {'path': 'capture_engine.py', 'bytes': 20432, 'sha256': 'd29b5817960f3d22a6d5957eae4cec2ff5a762e38de5293197eb38a6e97f0f15', 'blob': 'f97744301b4012851c01fbd4116d0933a46a4b7f'}, {'path': 'capture_profile.py', 'bytes': 11753, 'sha256': 'aab01051595246e5177f20237f0324dd77263fd65c470ca78df54ce69766381f', 'blob': 'c98d0f5d78c513acf137e00be23b684ea4628814'}, {'path': 'comparison/ONE_ORIGIN_DOMAIN.json', 'bytes': 2228, 'sha256': '4cb86e70341f2c55587a87c00ceb24a7b4e4dc16d0536a5280535d99e33d75d2', 'blob': 'a57e5cad31ae683089c4b0e4e720aa4910f88e93'}, {'path': 'container_bootstrap.py', 'bytes': 6260, 'sha256': 'e1b4e0d0d3048c92112497920a4804b65b0816d6ae15ac7e0ab46d6c387b341a', 'blob': '8b45769bfcbb4953340ab5e67ac657a95b3a5fba'}, {'path': 'container_checks.py', 'bytes': 7507, 'sha256': 'f8e10bdb12e304a5fdb64fe637da50293bd80d344f1d3a606e802101c17c19da', 'blob': '79fced1d4a18285a7cca94dae47d4b506c9ae233'}, {'path': 'control_accounting.py', 'bytes': 2699, 'sha256': '4e9e959ff67ea8baee93a4b6788034f5f5c8c56c0812c2ca2cb25530dc878128', 'blob': '80490ff53fbf77f668efa23034de5c2e12ccd37f'}, {'path': 'elf_inventory.py', 'bytes': 24790, 'sha256': '52d5e2b7ea60aef55b0f245d8a0dd67a371aba68fe4e84d60332e56684e50339', 'blob': '2ce3c54e5bbb585bc2369bcaefae06276dce71ee'}, {'path': 'host_sender.py', 'bytes': 3738, 'sha256': '8c90b5ed167719d7fd5f597ffa96a0bd82cc2f4d3dcb902fa4b639d19132484f', 'blob': 'b80a90c9e3d16871e974a2a5cb0da2b09f218818'}, {'path': 'jre_inventory.py', 'bytes': 29477, 'sha256': 'aa883f6972b5c963cf57d26ba18112dfa124846e9ba8e5aa92973abdb185b62d', 'blob': '9fe24cc2fc041493e68692147fe3c73292297770'}, {'path': 'provider-facts/CONSUMER_API.json', 'bytes': 5732, 'sha256': 'e2efe9391bfba57b7126587581bf1286c4186d0509655a85eab948b573e074c6', 'blob': '7ce74ad7ce003b7a438e51308d6996ba4b3a6c01'}, {'path': 'provider-facts/CONTAINER_VIEW_MANIFEST.json', 'bytes': 1362, 'sha256': '2c777b780edc6aa4ff79acd6d6ebd97fd454a93bd95887cb2724b4ef5d4794f8', 'blob': '91291a4b9cbe4fa0cbf085afb7211dd4622c028f'}, {'path': 'provider-facts/ELF_READER_CONTRACT.json', 'bytes': 4000, 'sha256': '209b0421fff1aad0b3f1eaa449cf4cdba9be78e83d081dcbe11ae137dcf2c27e', 'blob': '8c6d3e4b039bf281e3b67cdc9c6917c13b84b520'}, {'path': 'provider-facts/INTEGRATION_CONTRACT.json', 'bytes': 3150, 'sha256': '5a8a5f07f8cdb5cc67aff7df78c2caa4a5f8db1a89bb59597ff3438124d260a5', 'blob': '461c6f7c0383cf87bd213892465c54838bbc6e88'}, {'path': 'provider-facts/LIVE_BIND_CONTRACT.json', 'bytes': 1702, 'sha256': 'ef9ce137350e6a20012d91061f5354c16280fa5af6d8e569aca9b2f57165aa04', 'blob': 'f6d0dd1d940527d5830c3fd8c01e6d0b8edc3ca0'}, {'path': 'provider-facts/MANIFEST.json', 'bytes': 4143, 'sha256': '172bcd20e928c2f422300c33ea5849dd18fe5a32bc60b620f93323278ae54086', 'blob': 'c526e4afa7c8ef43b267697e818764c2896a7df7'}, {'path': 'provider-facts/SOURCE_CONTRACT.json', 'bytes': 4299, 'sha256': '86fde71ae60e3526f634423e8b70dc9ddaf371c0ddf47dd906dcac956379723b', 'blob': 'efcee68e3a8ea3fbd2138809b5ac7f29d4c940e2'}, {'path': 'provider/host_python_collector.py', 'bytes': 39639, 'sha256': 'df7784890b42a5778a072ff1c53ba3fd8324b430fa766766a77bafc293a80df9', 'blob': '9aa402464480a8fc747c8098c755f45fa63e67a5'}, {'path': 'provider/profile_contract.py', 'bytes': 40701, 'sha256': 'bc8dbb55a90e3f33d0c9e2e3a9e0a43527b43e645b56f15fe4d18d3021d068eb', 'blob': 'd3161c93b4fef0cee3086ae66e3a3bf9dc856514'}, {'path': 'provider/provider_view.py', 'bytes': 15029, 'sha256': 'ce1de8b1a98ef08a68548517822cf3c7199e9ed599472256c103e8ea3206a2e3', 'blob': '1ded3bb98fc7c595c7273f8358d73e046d18e3e2'}, {'path': 'reused-v6/acceptance.py', 'bytes': 3573, 'sha256': 'a727c2f9558b74320cac3f3e1c1834d467d3b2a629ecb9cb9992663209fd178f', 'blob': '8900e60daa90f7b30c13e1d7f0f1c97acf0069b9'}, {'path': 'reused-v6/capture_protocol.py', 'bytes': 12891, 'sha256': 'b2c688b88373a9972fa78ffc11d3c38169d6d032880f874e0d71407262e49f57', 'blob': '11fc719d25e46840592d0cceaa92c8941483365d'}, {'path': 'reused-v6/inner_console.py', 'bytes': 19234, 'sha256': '9014a35c67f28ed02d1c12633b385535d23389de7eaf7e776cba263ca45da3af', 'blob': 'b0a2acec849d10f530e4d76fb369bcfdd9ec6b35'}, {'path': 'reused-v6/runtime_probe_v5.py', 'bytes': 12734, 'sha256': '89531f5809225a6e6336be7f558bf9b8381601877444d3b125de7d8e5d0137b6', 'blob': 'f09bfeaff59d89ba3e046fe4a339accbee6b3b7c'}, {'path': 'run_worker.py', 'bytes': 16712, 'sha256': '5df09c6453532638288a2a4e98762d4adc2f923671a8dcc83ae6bd569f546f3d', 'blob': '946cd48f04cd11b500cbc6a15c3861f9f5071a9a'}, {'path': 'runtime_stage.py', 'bytes': 18052, 'sha256': '2022335cbe5c7a02da37ba45c0f2e8474ddfa5b7e4e532fa3fedd0651b8894d8', 'blob': '160fe604f493177b3b401689dc5b7ddf0a7c6e3b'}, {'path': 'runtime_stage_v2.py', 'bytes': 5929, 'sha256': '78105d4f42628538edeb5d140befec227c884ffb1680dbb918341a5b1b04bd2d', 'blob': '169880070e19bb2acda63aae2d27be37a853677d'}, {'path': 'worker_callbacks.py', 'bytes': 17727, 'sha256': '786bcefdead65061449bc0db6ba916e11c464cf49bac53f2e0171730e0292f3d', 'blob': '81323458bdad10bcdfecb03e589919c7b0f43482'}, {'path': 'worker_watchdog.py', 'bytes': 2542, 'sha256': 'a7ecf01c043027fa95fc9e2f3e291f33159451219e95cc34707b5ece2ff09efe', 'blob': '652068ddd981e8a76a9b4a0d09a2d848334f8377'}, {'path': 'SOURCE_MANIFEST.json', 'bytes': 6832, 'sha256': '6c1b42430a2d734809d867f772917290c5dd4a60dd504c102fa8bb152196d9da', 'blob': 'efb078187816a00f84cf107137b2337f734d3d6f'}]}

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
            and sum(row["bytes"] for row in rows) == 404403, "exact_32_source_and_manifest_scope")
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
    print(json.dumps({"staged_source_files": 32, "source_bytes": 404403,
                      "scope": CONFIG["scope"], "root": str(root), "runtime_started": False}))

if __name__ == "__main__":
    main()
