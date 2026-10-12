"""Static image contract: required notices are readable without checkout modes."""
from pathlib import Path
import shlex
import unittest

DOCKERFILE = Path(__file__).resolve().parents[1] / "Dockerfile"
REQUIRED = {
    "/usr/share/doc/ironleaf/LICENSE",
    "/usr/share/doc/ironleaf/THIRD_PARTY_NOTICES.md",
    "/usr/share/doc/ironleaf/docs/M81_LOCKED_DEPENDENCY_LICENSES.md",
    "/usr/share/doc/ironleaf/docs/PROVENANCE.md",
}


def document_modes(recipe):
    """Resolve explicit direct COPY modes for the four required runtime docs."""
    runtime = False
    modes = {}
    for line in recipe.splitlines():
        words = shlex.split(line, comments=True) if not line.rstrip().endswith("\\") else []
        if not words:
            continue
        if words[0].upper() == "FROM":
            runtime = words[-2:] == ["AS", "runtime"]
        if not runtime or words[0].upper() != "COPY":
            continue
        args = words[1:]
        flags = []
        while args and args[0].startswith("--"):
            flags.append(args.pop(0))
        if any(flag.startswith("--from=") for flag in flags) or len(args) < 2:
            continue
        mode_flags = [flag for flag in flags if flag.startswith("--chmod=")]
        mode = int(mode_flags[0].split("=", 1)[1], 8) if len(mode_flags) == 1 else None
        for source in args[:-1]:
            destination = str(Path(args[-1]) / Path(source).name)
            if destination in REQUIRED:
                if destination in modes:
                    raise ValueError("duplicate runtime documentation destination")
                modes[destination] = mode
    return modes


class RuntimeDocumentModes(unittest.TestCase):
    def test_all_required_runtime_documents_have_explicit_readable_modes(self):
        modes = document_modes(DOCKERFILE.read_text())
        self.assertEqual(set(modes), REQUIRED)
        for destination, mode in modes.items():
            with self.subTest(path=destination):
                self.assertEqual(mode, 0o644, "public notice mode must be independent of checkout umask")

    def test_check_detects_checkout_mode_inheritance(self):
        previous = DOCKERFILE.read_text().replace("COPY --chmod=0644 ", "COPY ")
        self.assertEqual(document_modes(previous), dict.fromkeys(REQUIRED))


if __name__ == "__main__":
    unittest.main()
