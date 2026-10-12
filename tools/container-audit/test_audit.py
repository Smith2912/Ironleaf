"""Synthetic text/files only; no Cargo, container, native or socket execution."""
import copy
import hashlib
import json
from pathlib import Path
import tempfile
import unittest

from audit import MAX_BYTES, audit

HERE = Path(__file__).parent


class AuditTests(unittest.TestCase):
    def setUp(self):
        self.text = (HERE / "fixtures/Dockerfile.synthetic").read_text()
        self.policy = json.loads((HERE / "fixtures/policy.synthetic.json").read_text())

    def refused(self, text=None, policy=None):
        self.assertTrue(audit(self.text if text is None else text,
                              self.policy if policy is None else policy))

    def test_valid_declarations(self):
        self.assertEqual(audit(self.text, self.policy), [])

    def test_unpinned_image(self):
        self.refused(self.text.replace("@sha256:" + "a" * 64, ""))

    def test_wrong_bin(self):
        self.refused(self.text.replace("--bin example-server", "--bin ironleaf-status-host"))

    def test_misleading_targets(self):
        for name in ("ironleaf-host", "ironleaf-status-host", "ironleaf-worker-dummy"):
            with self.subTest(name=name):
                policy = copy.deepcopy(self.policy)
                policy["production"]["bin"] = name
                self.refused(policy=policy)

    def test_missing_locked(self):
        self.refused(self.text.replace(" --locked", ""))

    def test_excess_jobs(self):
        self.refused(self.text.replace("-j 2", "-j 8"))

    def test_shell_start(self):
        self.refused(self.text.replace('["/usr/local/bin/example-server"]', "example-server"))

    def test_wildcard_copy(self):
        policy = copy.deepcopy(self.policy)
        policy["copies"][0]["sources"] = ["crates/*"]
        self.refused(policy=policy)

    def test_copy_everything(self):
        self.refused(self.text.replace('["Cargo.toml", "/source/"]', '[".", "/source/"]'))

    def test_legacy_names(self):
        for path in ("Pumpkin/Cargo.toml", "docs/governance/README.md", "server.jar"):
            with self.subTest(path=path):
                policy = copy.deepcopy(self.policy)
                policy["graph"]["inputs"][path] = "c" * 64
                self.refused(policy=policy)

    def test_missing_review(self):
        policy = copy.deepcopy(self.policy)
        policy["graph"]["review_receipt"] = ""
        self.refused(policy=policy)

    def test_missing_lock(self):
        policy = copy.deepcopy(self.policy)
        del policy["graph"]["inputs"]["Cargo.lock"]
        self.refused(policy=policy)

    def test_unknown_external_copy_stage(self):
        self.refused(self.text.replace("--from=builder", "--from=external-image"))

    def test_undeclared_run(self):
        self.refused(self.text.replace("USER 10001", "RUN arbitrary-helper\nUSER 10001"))

    def test_shell_build_chain(self):
        policy = copy.deepcopy(self.policy)
        policy["reviewed_runs"][0] += " && arbitrary-helper"
        self.refused(self.text.replace(" -j 2", " -j 2 && arbitrary-helper"), policy)

    def test_unknown_dialect(self):
        self.refused(self.text + "ADD archive.tar /app\n")
        self.refused(self.text + "RUN <<EOF\nhelper\nEOF\n")

    def test_input_bound(self):
        self.refused("#" * (MAX_BYTES + 1))

    def test_malformed_policy_and_copy(self):
        for policy in ([], {}, {"schema": 1, "production": None}):
            self.refused(policy=policy)
        self.refused(self.text.replace('["/source/target/release/example-server", "/usr/local/bin/example-server"]', "{}"))

    def test_native_declaration(self):
        policy = copy.deepcopy(self.policy)
        policy["native"] = {"enabled": True}
        self.refused(policy=policy)
        policy["native"].update(target="x86_64-unknown-linux-gnu", version="3.5.9",
                                sha256="d" * 64, review_receipt="synthetic-only",
                                runtime_files=["/openssl/lib/libcrypto.so.3"])
        self.refused(policy=policy)  # no matching target build or runtime copy

    def test_native_valid_static_declarations(self):
        policy = copy.deepcopy(self.policy)
        policy["native"] = {"enabled": True, "target": "x86_64-unknown-linux-gnu",
                            "version": "3.5.9", "sha256": "d" * 64,
                            "review_receipt": "synthetic-only",
                            "runtime_files": ["/openssl/lib/libcrypto.so.3"]}
        policy["reviewed_runs"][0] += " --target x86_64-unknown-linux-gnu"
        policy["copies"][-1]["sources"] = ["/source/target/x86_64-unknown-linux-gnu/release/example-server"]
        native_copy = {"from": "builder", "sources": ["/openssl/lib/libcrypto.so.3"],
                       "destination": "/usr/local/lib/libcrypto.so.3"}
        policy["copies"].append(native_copy)
        text = self.text.replace(" -j 2", " -j 2 --target x86_64-unknown-linux-gnu")
        text = text.replace("/source/target/release/example-server", "/source/target/x86_64-unknown-linux-gnu/release/example-server")
        text = text.replace("USER 10001", 'COPY --from=builder ["/openssl/lib/libcrypto.so.3", "/usr/local/lib/libcrypto.so.3"]\nUSER 10001')
        self.assertEqual(audit(text, policy), [])
        for version in ("3.5.7", "latest"):
            policy["native"]["version"] = version
            self.refused(text, policy)

    def test_declared_features_match(self):
        policy = copy.deepcopy(self.policy)
        policy["production"]["features"] = ["production"]
        policy["reviewed_runs"][0] += " --no-default-features --features production"
        text = self.text.replace(" -j 2", " -j 2 --no-default-features --features production")
        self.assertEqual(audit(text, policy), [])
        self.refused(text.replace("--features production", "--features different"), policy)

    def test_duplicate_startup(self):
        self.refused(self.text + 'CMD ["/usr/local/bin/example-server"]\n')

    def test_artifact_copy_must_reach_start_location(self):
        policy = copy.deepcopy(self.policy)
        policy["copies"][-1]["destination"] = "/unused/example-server"
        self.refused(self.text.replace('"/usr/local/bin/example-server"]\nUSER', '"/unused/example-server"]\nUSER'), policy)

    def test_context_manifest_package_disagrees(self):
        with tempfile.TemporaryDirectory(prefix="ironleaf-static-audit-") as directory:
            root = Path(directory)
            policy = copy.deepcopy(self.policy)
            for path in policy["graph"]["inputs"]:
                target = root / path
                target.parent.mkdir(parents=True, exist_ok=True)
                content = '[package]\nname="different"\n' if path == policy["production"]["manifest"] else "# synthetic\n"
                target.write_text(content)
                policy["graph"]["inputs"][path] = hashlib.sha256(content.encode()).hexdigest()
            self.assertTrue(any("package mismatch" in e for e in audit(self.text, policy, root)))

    def test_wrong_runtime_stage(self):
        self.refused(self.text + "FROM debian:example@sha256:" + "e" * 64 + " AS empty\n")

    def test_context_hashes_and_manifest(self):
        with tempfile.TemporaryDirectory(prefix="ironleaf-static-audit-") as directory:
            root = Path(directory)
            files = {"Cargo.toml": '[workspace]\nmembers=["crates/example-server"]\n',
                     "Cargo.lock": "# synthetic lock, never consumed by Cargo\n",
                     "crates/example-server/Cargo.toml": '[package]\nname="example-server"\nversion="0.0.0"\n',
                     "crates/example-server/src/main.rs": "// synthetic source; no executable body\n"}
            policy = copy.deepcopy(self.policy)
            for path, value in files.items():
                target = root / path
                target.parent.mkdir(parents=True, exist_ok=True)
                target.write_text(value)
                policy["graph"]["inputs"][path] = hashlib.sha256(value.encode()).hexdigest()
            self.assertEqual(audit(self.text, policy, root), [])
            (root / "Cargo.lock").write_text("changed")
            self.assertTrue(any("hash mismatch" in e for e in audit(self.text, policy, root)))
            (root / "Cargo.toml").unlink()
            self.assertTrue(any("missing/escaping" in e for e in audit(self.text, policy, root)))

    def test_escaping_symlink(self):
        with tempfile.TemporaryDirectory(prefix="ironleaf-static-audit-") as directory:
            (Path(directory) / "Cargo.toml").symlink_to("/etc/passwd")
            self.assertTrue(any("escaping" in e for e in audit(self.text, self.policy, directory)))


if __name__ == "__main__":
    unittest.main()
