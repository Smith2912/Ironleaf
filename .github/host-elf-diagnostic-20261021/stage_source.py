"""One finite authenticated transfer of pinned ORIGINAL control source; no runtime."""
import base64, hashlib, json, os, re, stat, time, urllib.request
from pathlib import Path

# Filled with immutable reviewed data by ROOT's proposal generator.
CONFIG = {'branch': 'codex/actions-host-elf-diagnostic-20261021-01', 'scope': 'c3b2f51ca62c4b68a174e891cd10720142e63be91369ae842919cdda4eeffffa', 'rows': [{'path': 'diagnostic_entry.py', 'bytes': 7811, 'sha256': '0fe5d8dc8b8d5122d58d16c147418061a4ece90301d7cab8e61011a7627e8268', 'blob': 'b1fc71a6654844153069506b778c53c6b18b5db9'}, {'path': 'elf_inventory.py', 'bytes': 12225, 'sha256': '3eab7267dbbe31ea1c1b0d78f1364077463455f5610cb81b331b3b4beb7391bd', 'blob': '1a4bcd81f3d40e21c03eeca93276b61b02754a10'}, {'path': 'host_python_collector.py', 'bytes': 36007, 'sha256': 'e869928ac9c5416effe474778a63022d4b65afec6932822d2730258595fccee1', 'blob': '0a00a8b3d4e55eb1f4c4cc0b222827c347e02073'}, {'path': 'profile_contract.py', 'bytes': 25434, 'sha256': '2d080cd131a543386308b5f255c14cfdc2992e84520aba08badc4f3f85b19944', 'blob': '79adbd5e6c1fb9352cd65392b817ebea084bccd1'}, {'path': 'README.md', 'bytes': 2919, 'sha256': '602efb0adfc2650e6578b0f58ae01da0e058da3c5fcd47dcd5958625ba56604d', 'blob': 'c2c70ba3880dff982defe7665f92dc5a32cacb80'}, {'path': 'STATIC_SOURCE_PROOF.json', 'bytes': 1364, 'sha256': '0358af13b519bb98d981eee700ddeed7f636eab17c7215c550aac46344f9bddd', 'blob': '1bfea3a1c1c3cd535a1074d1665dd59dd8775905'}, {'path': 'test_failure_context.py', 'bytes': 6300, 'sha256': '8d33948f8d510f43a56570c703f57b9eabba37eed70063d9668bb2c36a47906b', 'blob': '663a37b78a3e43cd01d31d9e04e0b5389fdfc1bf'}], 'manifest_b64': 'ewogICJzY2hlbWEiOiAiaXJvbmxlYWYtaG9zdC1wcm92aWRlci1kaWFnbm9zdGljLXNvdXJjZS12MSIsCiAgInN0YXR1cyI6ICJGUk9aRU5fU09VUkNFX09OTFlfUEVORElOR19ST09UX1JFVklFV19OT19FWEVDVVRJT04iLAogICJmaWxlcyI6IFsKICAgIHsKICAgICAgInBhdGgiOiAiZGlhZ25vc3RpY19lbnRyeS5weSIsCiAgICAgICJieXRlcyI6IDc4MTEsCiAgICAgICJzaGEyNTYiOiAiMGZlNWQ4ZGM4YjhkNTEyMmQ1OGQxNmMxNDc0MTgwNjFhNGVjZTkwMzAxZDdjYWI4ZTYxMDExYTc2MjdlODI2OCIKICAgIH0sCiAgICB7CiAgICAgICJwYXRoIjogImVsZl9pbnZlbnRvcnkucHkiLAogICAgICAiYnl0ZXMiOiAxMjIyNSwKICAgICAgInNoYTI1NiI6ICIzZWFiNzI2N2RiYmUzMWVhMWMxYjBkNzhmMTM2NDA3NzQ2MzQ1NWY1NjEwY2I4MWIzMzFiM2I0YmViNzM5MWJkIgogICAgfSwKICAgIHsKICAgICAgInBhdGgiOiAiaG9zdF9weXRob25fY29sbGVjdG9yLnB5IiwKICAgICAgImJ5dGVzIjogMzYwMDcsCiAgICAgICJzaGEyNTYiOiAiZTg2OTkyOGFjOWM1NDE2ZWZmZTQ3NDc3OGE2MzAyMmQ0YjY1YWZlYzY5MzI4MjJkMjczMDI1ODU5NWZjY2VlMSIKICAgIH0sCiAgICB7CiAgICAgICJwYXRoIjogInByb2ZpbGVfY29udHJhY3QucHkiLAogICAgICAiYnl0ZXMiOiAyNTQzNCwKICAgICAgInNoYTI1NiI6ICIyZDA4MGNkMTMxYTU0MzM4NjMwOGI1ZjI1NWMxNGNmZGMyOTkyZTg0NTIwYWJhMDhiYWRjNGYzZjg1YjE5OTQ0IgogICAgfSwKICAgIHsKICAgICAgInBhdGgiOiAiUkVBRE1FLm1kIiwKICAgICAgImJ5dGVzIjogMjkxOSwKICAgICAgInNoYTI1NiI6ICI2MDJlZmIwYWRmYzI2NTBlNjU3OGIwZjU4YWUwMWRhMGUwNThkYTNjNWZjZDQ3ZGNkNTk1ODYyNWJhNTY2MDRkIgogICAgfSwKICAgIHsKICAgICAgInBhdGgiOiAiU1RBVElDX1NPVVJDRV9QUk9PRi5qc29uIiwKICAgICAgImJ5dGVzIjogMTM2NCwKICAgICAgInNoYTI1NiI6ICIwMzU4YWYxM2I1MTliYjk4ZDk4MWVlZTcwMGRkZWVkN2Y2MzZlYWIxN2M3MjE1YzU1MGFhYzQ2MzQ0ZjliZGRkIgogICAgfSwKICAgIHsKICAgICAgInBhdGgiOiAidGVzdF9mYWlsdXJlX2NvbnRleHQucHkiLAogICAgICAiYnl0ZXMiOiA2MzAwLAogICAgICAic2hhMjU2IjogIjhkMzM5NDhmOGQ1MTBmNDNhNTY1NzBjNzAzZjU3YjllYWJiYTM3ZWVkNzAwNjNkOTY2OGJiMmMzNmE0NzkwNmIiCiAgICB9CiAgXSwKICAidG90YWxfcGF5bG9hZF9ieXRlcyI6IDkyMDYwLAogICJpbnB1dHMiOiBbCiAgICB7CiAgICAgICJwYXRoIjogIi4uL1JFRl9IT1NUX1BZVEhPTl9QUk9GSUxFLTIwMjYxMDIxL3plcm8tY29weS12My9ob3N0X3B5dGhvbl9jb2xsZWN0b3IucHkiLAogICAgICAiYnl0ZXMiOiAzMTQ0OCwKICAgICAgInNoYTI1NiI6ICIyZjlkNzRhNjlmZDA2ZTE0ODg1ZGNhNjliNTU3NDgxNjRjMzkyMjViYmIyNDc1YmJiYWM2NDViNTg1MWJhZDY3IgogICAgfSwKICAgIHsKICAgICAgInBhdGgiOiAiLi4vUkVGX0hPU1RfUFlUSE9OX1BST0ZJTEUtMjAyNjEwMjEvemVyby1jb3B5LXYzL01BTklGRVNULmpzb24iLAogICAgICAiYnl0ZXMiOiAzMzY1LAogICAgICAic2hhMjU2IjogImEzZmFjNjM3ZDk4NmQzY2YyZWFhNDY3M2YyNzQ1ODFjZmI3OGE0ZjU2YmJkZjg0YThjNmRkMTQ1MjZiYjQ1ZDYiCiAgICB9LAogICAgewogICAgICAicGF0aCI6ICIuLi9BQ1RVQUxfT1JJR0lOX1JFRkVSRU5DRV9BQ1RJT05TLTIwMjYxMDIxL3NvbGUtb2JzZXJ2ZXIvQUNUVUFMX1dPUktFUl9SRVNVTFRfRVhBQ1QuanNvbiIsCiAgICAgICJieXRlcyI6IDYwMCwKICAgICAgInNoYTI1NiI6ICI0NTFmYWEwODllMGQzMWE2M2NiZTdhNDM2MjhjNzY1YmNmMGI5NTU4NTg3MDM4M2U0NWQ5ZGM4NGE3NjMyNzU0IgogICAgfSwKICAgIHsKICAgICAgInBhdGgiOiAiLi4vQUNUVUFMX09SSUdJTl9SRUZFUkVOQ0VfQUNUSU9OUy0yMDI2MTAyMS9zb2xlLW9ic2VydmVyL0VWSURFTkNFX01BTklGRVNULmpzb24iLAogICAgICAiYnl0ZXMiOiA2NDY3LAogICAgICAic2hhMjU2IjogIjE3YWIyNTYxZTlhMDUwNzU5NGRlYjVhNmZkNGUzZThjZGYzOTk2MzM5YWMxNjljZmJhOTk2ZDhkNzU2MDZjNDEiCiAgICB9CiAgXSwKICAibGltaXRzIjogewogICAgInByb3ZpZGVyX2VudHJpZXMiOiAyMDQ4LAogICAgInByb3ZpZGVyX2JvZHlfcmVhZF9ieXRlcyI6IDUzNjg3MDkxMiwKICAgICJkZXB0aCI6IDE2LAogICAgInNvZnRfd29ya19zZWNvbmRzIjogNTgsCiAgICAiYWJzb2x1dGVfaGFyZF9zZWNvbmRzIjogNjAsCiAgICAiaGVhZGVyX3ByZWZpeF9ieXRlcyI6IDY0LAogICAgImFkZGl0aW9uYWxfZGlhZ25vc3RpY19ib2R5X3JlYWRzIjogMCwKICAgICJvd25lZF9jb250cm9sX3JlYWRfYnl0ZXMiOiAxMzEwNzIsCiAgICAic3Rkb3V0X0pTT05fYnl0ZXMiOiA2NTUzNgogIH0sCiAgInNjb3BlIjogIk9uZSB1bmNoYW5nZWQgc3RyaWN0IGluaXRpYWwgY29sbGVjdGlvbiB3aXRoIGJvdW5kZWQgZmFpbHVyZSBjb250ZXh0OyBubyBwcm9jZXNzL25ldHdvcmsvRG9ja2VyL0pWTS9hbHRlcm5hdGUtcm9vdC9ndWFyZCByZWxheGF0aW9uIiwKICAibW9kZWxfc291cmNlX2NvdW50IjogNSwKICAibW9kZWxzX2V4ZWN1dGVkIjogZmFsc2UsCiAgImFsbG9jYXRpb25zIjogewogICAgImNvbXBpbGVycyI6IDAsCiAgICAiSlZNIjogMCwKICAgICJDSSI6IDAsCiAgICAiaG9zdF9wcm9iZSI6IDAKICB9Cn0K', 'expires_utc_epoch': 1792641600}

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
    require(time.time() + 450 < CONFIG["expires_utc_epoch"], "remaining_approved_window")
    parent = Path.home()
    ordinary_directory(parent)
    root = parent / ("ironleaf-host-elf-" + run + "-1")
    root.mkdir(mode=0o700)
    ordinary_directory(root)
    token = os.environ.get("IRONLEAF_SOURCE_TOKEN", "")
    require(bool(token), "private_source_read_token_required")
    opener = urllib.request.build_opener(urllib.request.ProxyHandler({}), NoRedirect())
    rows = CONFIG["rows"]
    require(len(rows) == 7 and len({row["path"] for row in rows}) == 7
            and sum(row["bytes"] for row in rows) == 92060, "exact_7_diagnostic_source_scope")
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
    manifest = base64.b64decode(CONFIG["manifest_b64"], validate=True)
    require(hashlib.sha256(manifest).hexdigest() == CONFIG["scope"], "whole_worker_source_manifest")
    write_new(root, "MANIFEST.json", manifest)
    # The token is step-local and never forwarded as a container environment.
    print(json.dumps({"staged_source_files": 7, "source_bytes": 92060,
                      "scope": CONFIG["scope"], "root": str(root), "runtime_started": False}))

if __name__ == "__main__":
    main()
