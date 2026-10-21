"""One finite authenticated transfer of pinned ORIGINAL control source; no runtime."""
import base64, hashlib, json, os, re, stat, time, urllib.request
from pathlib import Path

# Filled with immutable reviewed data by ROOT's proposal generator.
CONFIG = {'branch': 'codex/actions-selected-runtime-preflight-20261021-01', 'scope': '77aa3b3a4fe0981cd784b205455af7b7816d24ad8005c9c4bff4fa47fbb83c81', 'rows': [{'path': 'diagnostic_entry.py', 'bytes': 11512, 'sha256': '60820e498187afd07611244f97677206ca81538b1321825f5161d40a1e05fc88', 'blob': '01592f1009c55628e07458f3d0863714b0833827'}, {'path': 'elf_inventory.py', 'bytes': 24790, 'sha256': '52d5e2b7ea60aef55b0f245d8a0dd67a371aba68fe4e84d60332e56684e50339', 'blob': '2ce3c54e5bbb585bc2369bcaefae06276dce71ee'}, {'path': 'FIXED_CHECK_PLAN.json', 'bytes': 1481, 'sha256': '844957d9ee1f2b99569a470ca9707b6a7be115b10c60f6a033f5719007e1aa2d', 'blob': 'f03e44a77789aabec990ddaeb2ec3f7289c421e3'}, {'path': 'host_python_collector.py', 'bytes': 39639, 'sha256': 'df7784890b42a5778a072ff1c53ba3fd8324b430fa766766a77bafc293a80df9', 'blob': '9aa402464480a8fc747c8098c755f45fa63e67a5'}, {'path': 'profile_contract.py', 'bytes': 47396, 'sha256': '4c10a1c232812a9289df7a016c976256ef691e75576ce6987147dc985f72ae3d', 'blob': '808a1c7216bd896b7980ff602876fdb004443840'}, {'path': 'README.md', 'bytes': 3441, 'sha256': '94b21a26ead2977e4267af7b1ec8d1e19a5ca7da210ecf410ad435ecb0e6f50d', 'blob': '4eed3438466d589fc6a4fe36de08a8d51a8dec5f'}, {'path': 'STATIC_SOURCE_PROOF.json', 'bytes': 1606, 'sha256': '8fa1a5e29db079d2a8cf1c6c32b8663f15f211345fcd57f9b691f5800f20bf8e', 'blob': '3e8fca323ad16b8bf8006c627a29237c36680818'}, {'path': 'test_entry_seams.py', 'bytes': 7040, 'sha256': 'bfd1a23d27d4bcaf01d454f141052e6153dded62b1e909b7de1c78cf16412e42', 'blob': '61bfd3e775145129139372067265c9fbd5828750'}], 'manifest_b64': 'ewogICJzY2hlbWEiOiAiaXJvbmxlYWYtaG9zdC1wcm92aWRlci1kaWFnbm9zdGljLXNvdXJjZS12MSIsCiAgInN0YXR1cyI6ICJGUk9aRU5fU09VUkNFX09OTFlfUEVORElOR19ST09UX1JFVklFV19OT19FWEVDVVRJT04iLAogICJmaWxlcyI6IFsKICAgIHsKICAgICAgInBhdGgiOiAiZGlhZ25vc3RpY19lbnRyeS5weSIsCiAgICAgICJieXRlcyI6IDExNTEyLAogICAgICAic2hhMjU2IjogIjYwODIwZTQ5ODE4N2FmZDA3NjExMjQ0Zjk3Njc3MjA2Y2E4MTUzOGIxMzIxODI1ZjUxNjFkNDBhMWUwNWZjODgiCiAgICB9LAogICAgewogICAgICAicGF0aCI6ICJlbGZfaW52ZW50b3J5LnB5IiwKICAgICAgImJ5dGVzIjogMjQ3OTAsCiAgICAgICJzaGEyNTYiOiAiNTJkNWUyYjdlYTYwYWVmNTViMGYyNDVkOGEwZGQ2N2EzNzFhYmE2OGZlNGU4NGQ2MDMzMmU1NjY4NGU1MDMzOSIKICAgIH0sCiAgICB7CiAgICAgICJwYXRoIjogIkZJWEVEX0NIRUNLX1BMQU4uanNvbiIsCiAgICAgICJieXRlcyI6IDE0ODEsCiAgICAgICJzaGEyNTYiOiAiODQ0OTU3ZDllZTFmMmI5OTU2OWE0NzBjYTk3MDdiNmE3YmUxMTViMTBjNjBmNmEwMzNmNTcxOTAwN2UxYWEyZCIKICAgIH0sCiAgICB7CiAgICAgICJwYXRoIjogImhvc3RfcHl0aG9uX2NvbGxlY3Rvci5weSIsCiAgICAgICJieXRlcyI6IDM5NjM5LAogICAgICAic2hhMjU2IjogImRmNzc4NDg5MGI0MmE1Nzc4YTA3MmZmMWM1M2JhM2ZkODMyNGI0MzBmYTc2Njc2NmE3N2JhZmMyOTNhODBkZjkiCiAgICB9LAogICAgewogICAgICAicGF0aCI6ICJwcm9maWxlX2NvbnRyYWN0LnB5IiwKICAgICAgImJ5dGVzIjogNDczOTYsCiAgICAgICJzaGEyNTYiOiAiNGMxMGExYzIzMjgxMmE5Mjg5ZGY3YTAxNmM5NzYyNTZlZjY5MWU3NTU3NmNlNjk4NzE0N2RjOTg1ZjcyYWUzZCIKICAgIH0sCiAgICB7CiAgICAgICJwYXRoIjogIlJFQURNRS5tZCIsCiAgICAgICJieXRlcyI6IDM0NDEsCiAgICAgICJzaGEyNTYiOiAiOTRiMjFhMjZlYWQyOTc3ZTQyNjdhZjdiMWVjOGQxZTE5YTVjYTdkYTIxMGVjZjQxMGFkNDM1ZWNiMGU2ZjUwZCIKICAgIH0sCiAgICB7CiAgICAgICJwYXRoIjogIlNUQVRJQ19TT1VSQ0VfUFJPT0YuanNvbiIsCiAgICAgICJieXRlcyI6IDE2MDYsCiAgICAgICJzaGEyNTYiOiAiOGZhMWE1ZTI5ZGIwNzlkMmE4Y2YxYzZjMzJiODY2M2YxNWYyMTEzNDVmY2Q1N2Y5YjY5MWY1ODAwZjIwYmY4ZSIKICAgIH0sCiAgICB7CiAgICAgICJwYXRoIjogInRlc3RfZW50cnlfc2VhbXMucHkiLAogICAgICAiYnl0ZXMiOiA3MDQwLAogICAgICAic2hhMjU2IjogImJmZDFhMjNkMjdkNGJjYWYwMWQ0NTRmMTQxMDUyZTYxNTNkZGVkNjJiMWU5MDliN2RlMWM3OGNmMTY0MTJlNDIiCiAgICB9CiAgXSwKICAidG90YWxfcGF5bG9hZF9ieXRlcyI6IDEzNjkwNSwKICAiZnV0dXJlX3JlcXVpcmVkX2ltcG9ydHMiOiBbCiAgICAiYXN0IiwKICAgICJiYXNlNjQiLAogICAgImNvbnRleHRsaWIiLAogICAgImRhdGFjbGFzc2VzIiwKICAgICJkYXRldGltZSIsCiAgICAiZXJybm8iLAogICAgImd6aXAiLAogICAgImhhc2hsaWIiLAogICAgImlwYWRkcmVzcyIsCiAgICAianNvbiIsCiAgICAibWF0aCIsCiAgICAib3MiLAogICAgInBhdGhsaWIiLAogICAgInJlIiwKICAgICJyZXNvdXJjZSIsCiAgICAic2VsZWN0b3JzIiwKICAgICJzaWduYWwiLAogICAgInNvY2tldCIsCiAgICAic3RhdCIsCiAgICAic3RydWN0IiwKICAgICJzdWJwcm9jZXNzIiwKICAgICJzeXMiLAogICAgInRhcmZpbGUiLAogICAgInRpbWUiLAogICAgInR5cGVzIiwKICAgICJ1cmxsaWIucGFyc2UiLAogICAgInVybGxpYi5yZXF1ZXN0IiwKICAgICJ6bGliIgogIF0sCiAgImZ1dHVyZV93b3JrZXJfbWFuaWZlc3Rfc2hhMjU2IjogIjZjMWI0MjQzMGEyZDczNDgwOWQ4NjdmNzcyOTE3MjkwYzVkZDRhNjBkZDUwNGMxMDJmYThiYjE1MjE5NmQ5ZGEiLAogICJmdXR1cmVfd29ya2VyX3NoYTI1NiI6ICI1ZGYwOWM2NDUzNTMyNjM4Mjg4YTJhNGU5ODc2MmQ0YWRjMmY5MjM2NzFhOGRjYzgzYWU2YmQ1NjlmNTQ2ZjNkIiwKICAiaW5wdXRfcGlucyI6IHsKICAgICJvbGRfZW50cnlfc2hhMjU2IjogIjBmZTVkOGRjOGI4ZDUxMjJkNThkMTZjMTQ3NDE4MDYxYTRlY2U5MDMwMWQ3Y2FiOGU2MTAxMWE3NjI3ZTgyNjgiLAogICAgImFsaWFzX21hbmlmZXN0X3NoYTI1NiI6ICI1OGY0NmE3YzFjOGRmZGU4M2FjZDliYjBiZDlkOTY2ZmVlOGMzMTI5MTA4OWMyOGIyNGZlNjRjY2M0ZDAyMWMwIiwKICAgICJFTEZfcHJvdmlkZXJfbWFuaWZlc3Rfc2hhMjU2IjogIjQ0MTJiNGYyMGEzNTRkY2QzMjA4M2FmNzgxNjkyMjljY2EyMTEyNDdjMWQxZDg5NDJjOGJmNDViNzM3MjdmOTEiCiAgfSwKICAibGltaXRzIjogewogICAgInByb3ZpZGVyX2VudHJpZXMiOiAyMDQ4LAogICAgInByb3ZpZGVyX2JvZHlfcmVhZF9ieXRlcyI6IDUzNjg3MDkxMiwKICAgICJkZXB0aCI6IDE2LAogICAgInNvZnRfd29ya19zZWNvbmRzIjogNTgsCiAgICAiYWJzb2x1dGVfaGFyZF9zZWNvbmRzIjogNjAsCiAgICAiYWRkaXRpb25hbF9hbGlhc19ib2R5X3JlYWRzIjogMCwKICAgICJvd25lZF9jb250cm9sX3JlYWRfYnl0ZXMiOiAxMzEwNzIsCiAgICAicGVyX2NvbnRyb2xfZmlsZV9ieXRlcyI6IDY1NTM2LAogICAgInN0ZG91dF9KU09OX2J5dGVzIjogNjU1MzYsCiAgICAicmVhc29uX2NoYXJhY3RlcnMiOiA0MDk2LAogICAgImFjdHVhbF9jb250cm9sX2J5dGVzX2luY2x1ZGluZ19tYW5pZmVzdCI6IDEyNjQ0MgogIH0sCiAgInNjb3BlIjogIk9uZSBzdHJpY3Qgc2VsZWN0ZWQgUHl0aG9uIGNvbGxlY3Rpb24gYW5kIHB1cmUgY2FjaGVkIGFsaWFzIHBsYW4uIEFsbCB0d2VsdmUgd2hvbGUtcnVudGltZSBncm91cHMgcmVwb3J0ZWQgd2l0aCByZW1haW5pbmcgcHJlcmVxdWlzaXRlcyBVTlZFUklGSUVEOyBubyBhY3R1YWwgcnVudGltZSBhZG1pc3Npb24uIiwKICAibW9kZWxfc291cmNlX2NvdW50IjogMiwKICAibW9kZWxzX2V4ZWN1dGVkIjogZmFsc2UsCiAgImFsbG9jYXRpb25zIjogewogICAgImNvbXBpbGVycyI6IDAsCiAgICAiSlZNIjogMCwKICAgICJDSSI6IDAsCiAgICAiaG9zdF9wcm9iZSI6IDAKICB9Cn0K', 'expires_utc_epoch': 1792641600}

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
    root = parent / ("ironleaf-selected-metadata-" + run + "-1")
    root.mkdir(mode=0o700)
    ordinary_directory(root)
    token = os.environ.get("IRONLEAF_SOURCE_TOKEN", "")
    require(bool(token), "private_source_read_token_required")
    opener = urllib.request.build_opener(urllib.request.ProxyHandler({}), NoRedirect())
    rows = CONFIG["rows"]
    require(len(rows) == 8 and len({row["path"] for row in rows}) == 8
            and sum(row["bytes"] for row in rows) == 136905, "exact_8_diagnostic_source_scope")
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
    print(json.dumps({"staged_source_files": 8, "source_bytes": 136905,
                      "scope": CONFIG["scope"], "root": str(root), "runtime_started": False}))

if __name__ == "__main__":
    main()
