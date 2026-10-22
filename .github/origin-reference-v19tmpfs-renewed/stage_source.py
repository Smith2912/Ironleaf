"""One finite authenticated transfer of pinned ORIGINAL control source; no runtime."""
import base64, hashlib, json, os, re, stat, time, urllib.request
from pathlib import Path

# Filled with immutable reviewed data by ROOT's proposal generator.
CONFIG = {'branch': 'codex/actions-origin-reference-v19tmpfs-renewed-20261022-01', 'scope': '05b14bb9c67c2d68ec97a9e236586dba4f732b865ae1fcef8ef07fc85ebf27fe', 'admission': {'schema': 'ironleaf-ROOT-approved-origin-run-v1', 'source_manifest_sha256': '05b14bb9c67c2d68ec97a9e236586dba4f732b865ae1fcef8ef07fc85ebf27fe', 'human_record_sha256': '5beebcefda3959b8199e0770266d8c1df1e116fdddebd5a39be9dbac33c1e2df', 'human_eula_acceptance': True, 'human_run_consent': True, 'expires_utc_epoch': 1792699200, 'resource_profile': 'ironleaf-origin-one512MiB-2cpu2304MiB64pids300s-v1', 'comparison_domain_sha256': '4cb86e70341f2c55587a87c00ceb24a7b4e4dc16d0536a5280535d99e33d75d2'}, 'rows': [{'path': 'README.md', 'bytes': 17879, 'sha256': '78f12f3b835ed4a540a778e25757eb5e2e1a9e1ecc94b96becfd4418a3235ad5', 'blob': '23ba6dbb4fb687212f54aee121ffaa259acd7c7e'}, {'path': 'capsule_sources.py', 'bytes': 8181, 'sha256': '9cc8d74738d6b376c25c2a9095b9ab4c1c9adca0194a89735b4e0b4c7448f279', 'blob': '11b8d3ef64c5937ea7628505c69f7cc8d45751c2'}, {'path': 'capture_controller.py', 'bytes': 55684, 'sha256': 'cc25c14b03b62e8f16b44c0f939304d752e0c5ba992b19c0761771aa0eb95b3f', 'blob': '7bd8fbae01546505a4aa5ae8056a10c0d1e257cd'}, {'path': 'capture_engine.py', 'bytes': 26640, 'sha256': '0e55c419463a5b034455f24653ccac9e25aadc428966fb0290a11b5ee23762a0', 'blob': '93a9b8d2de41338f88f87c8bce79f2b878e322e3'}, {'path': 'capture_profile.py', 'bytes': 11753, 'sha256': 'aab01051595246e5177f20237f0324dd77263fd65c470ca78df54ce69766381f', 'blob': 'c98d0f5d78c513acf137e00be23b684ea4628814'}, {'path': 'comparison/ONE_ORIGIN_DOMAIN.json', 'bytes': 2228, 'sha256': '4cb86e70341f2c55587a87c00ceb24a7b4e4dc16d0536a5280535d99e33d75d2', 'blob': 'a57e5cad31ae683089c4b0e4e720aa4910f88e93'}, {'path': 'container_bootstrap.py', 'bytes': 6304, 'sha256': '2bf9de3eaae04aa061390cc8182b9cce7fcaec394432fbd33fd7970c5328ef55', 'blob': 'dec8eeed601a06438788b4afa2fe187647b2f7b6'}, {'path': 'container_checks.py', 'bytes': 7506, 'sha256': '9698c1b02de597e9844edf5d115e64e9ffa373870fdeee426b2337944871884e', 'blob': '727d940202e9fd285b0dcbf11880b7a75525640f'}, {'path': 'control_accounting.py', 'bytes': 2699, 'sha256': '4e9e959ff67ea8baee93a4b6788034f5f5c8c56c0812c2ca2cb25530dc878128', 'blob': '80490ff53fbf77f668efa23034de5c2e12ccd37f'}, {'path': 'elf_inventory.py', 'bytes': 24790, 'sha256': '52d5e2b7ea60aef55b0f245d8a0dd67a371aba68fe4e84d60332e56684e50339', 'blob': '2ce3c54e5bbb585bc2369bcaefae06276dce71ee'}, {'path': 'host_sender.py', 'bytes': 3738, 'sha256': '8c90b5ed167719d7fd5f597ffa96a0bd82cc2f4d3dcb902fa4b639d19132484f', 'blob': 'b80a90c9e3d16871e974a2a5cb0da2b09f218818'}, {'path': 'jre_inventory.py', 'bytes': 33661, 'sha256': '030cccb7fce1462ada30f1a6dbff8b451a977d34697dbfb596d295861ad1b64d', 'blob': '63fa4f986ba0f9cd5913812f38949b25b6f5f4e0'}, {'path': 'provider-facts/CONSUMER_API.json', 'bytes': 8868, 'sha256': '4eebb6e49cc1e287f930f002254efb11c110d7d81b0c55b8b91d2463855e53b8', 'blob': '98044221a13b32c059937bcaa76d1f30ab09d3ca'}, {'path': 'provider-facts/CONTAINER_VIEW_MANIFEST.json', 'bytes': 3409, 'sha256': '0a46c0141ec9c1dc0fd4c0d01a59f6ec23bcfd018fd6fead58220a87ca573674', 'blob': '04d2400eca2d49f349543b6d8ac34de43cb17d01'}, {'path': 'provider-facts/ELF_READER_CONTRACT.json', 'bytes': 4552, 'sha256': '0ab3b018de30f5a821c9616a5323d5bdbc450b8a65fd6723fb9936ec74c580e4', 'blob': '17794333af7f2013a2a9e29632a543a53304616c'}, {'path': 'provider-facts/INTEGRATION_CONTRACT.json', 'bytes': 9974, 'sha256': '7afdd066221f45a35938c29b76e50ad6fef4f3271a74d355a0e535706773545b', 'blob': 'c7dd91f7b48d02600d404b93045331955908d69f'}, {'path': 'provider-facts/LIVE_BIND_CONTRACT.json', 'bytes': 2595, 'sha256': '2aed7d9d7d4152105fd2fd954c50c4376144b2ce86a8b2c5c1bbf93a6c4b0db6', 'blob': '7107ff773543e051043b4ed686595b0ec76b1d37'}, {'path': 'provider-facts/MANIFEST.json', 'bytes': 5328, 'sha256': 'a2f7882ce6f4a92ba0ded46a1a63606b663b68478947e3fb1c051adff5399a23', 'blob': '2d7fde8b7c39b18cf96d088cac430ec66d523186'}, {'path': 'provider-facts/SOURCE_CONTRACT.json', 'bytes': 5483, 'sha256': '053eadefcc22322f8eccfa2cc86a99546a5f32a7e4da8f4254cb31a6fab05c52', 'blob': '54e450def3bee8a3e79f3b2e649f18a5918987cb'}, {'path': 'provider/host_python_collector.py', 'bytes': 48109, 'sha256': '87e2f6e8e401d9a54fb4c064feb5ae71c5809e543b236f266ffcf5077e92b032', 'blob': '7744a03f60ed117dfb7c0008a055b9e5fffc0160'}, {'path': 'provider/profile_contract.py', 'bytes': 56611, 'sha256': '477dc768a3ff79b7e6f15b757ed01e9719cc2f493b2144307d3e53793f252eb0', 'blob': '2373d33003ccdf06015d4b075a3560a9aa425022'}, {'path': 'provider/provider_view.py', 'bytes': 16179, 'sha256': '92776c4bf2632a6d9aa026e53596369d7c32707fdffd4bac18756347c52095fc', 'blob': 'ddc8dccdc66bfa5306b135d38d60c94a46a70616'}, {'path': 'reused-v6/acceptance.py', 'bytes': 3573, 'sha256': 'a727c2f9558b74320cac3f3e1c1834d467d3b2a629ecb9cb9992663209fd178f', 'blob': '8900e60daa90f7b30c13e1d7f0f1c97acf0069b9'}, {'path': 'reused-v6/capture_protocol.py', 'bytes': 14660, 'sha256': '0c9dc5a763e2d3a4f25c49da2e787c3ebad7880ab3775442154d61930af05df9', 'blob': 'c34944dcb64377e911b03166ffeb6a1f7972a613'}, {'path': 'reused-v6/inner_console.py', 'bytes': 25096, 'sha256': '7252cb6915f62ebe46d58babe348e3e017b59f656efc7a2e9517e7c354047573', 'blob': 'b1842be17b2e229933a53693f42cb07c4ead4780'}, {'path': 'reused-v6/runtime_probe_v5.py', 'bytes': 12734, 'sha256': '89531f5809225a6e6336be7f558bf9b8381601877444d3b125de7d8e5d0137b6', 'blob': 'f09bfeaff59d89ba3e046fe4a339accbee6b3b7c'}, {'path': 'run_worker.py', 'bytes': 16712, 'sha256': '5df09c6453532638288a2a4e98762d4adc2f923671a8dcc83ae6bd569f546f3d', 'blob': '946cd48f04cd11b500cbc6a15c3861f9f5071a9a'}, {'path': 'runtime_stage.py', 'bytes': 18639, 'sha256': '6cd1fdd1b45ae12de02068a8169e30a4a9407feda15ba91487a16fc2f7af4a5e', 'blob': 'edee55e16a3d65e2d6e97bbface95465af376d45'}, {'path': 'runtime_stage_v2.py', 'bytes': 5929, 'sha256': '78105d4f42628538edeb5d140befec227c884ffb1680dbb918341a5b1b04bd2d', 'blob': '169880070e19bb2acda63aae2d27be37a853677d'}, {'path': 'worker_callbacks.py', 'bytes': 18288, 'sha256': '78f646dd29799b284c05389fd36e1ec078a78a1b2c6935c38cb7b57b992b79a8', 'blob': 'e1c86ea757245ac22766edfc6997813a7597118c'}, {'path': 'worker_watchdog.py', 'bytes': 2542, 'sha256': 'a7ecf01c043027fa95fc9e2f3e291f33159451219e95cc34707b5ece2ff09efe', 'blob': '652068ddd981e8a76a9b4a0d09a2d848334f8377'}, {'path': 'SOURCE_MANIFEST.json', 'bytes': 7099, 'sha256': '05b14bb9c67c2d68ec97a9e236586dba4f732b865ae1fcef8ef07fc85ebf27fe', 'blob': '20a9218514cff13d725f11b1da5563da19103d0c'}]}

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
            and sum(row["bytes"] for row in rows) == 487443, "exact_32_source_and_manifest_scope")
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
    print(json.dumps({"staged_source_files": 32, "source_bytes": 487443,
                      "scope": CONFIG["scope"], "root": str(root), "runtime_started": False}))

if __name__ == "__main__":
    main()
