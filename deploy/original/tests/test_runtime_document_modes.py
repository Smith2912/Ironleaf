"""Static image contract: public notices stay readable and traversable."""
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
DIRECTORIES = {str(Path(path).parent) for path in REQUIRED}


def document_permissions(recipe):
    """Track explicit doc modes in instruction order up to the runtime USER.

    COPY --chmod can also change destination directory modes, as observed in
    the exported image. Only the bounded direct chmod contract is modeled;
    no shell, Docker, executable or image is run by this source check.
    """
    runtime = False
    files = {}
    directories = dict.fromkeys(DIRECTORIES)
    for line in recipe.splitlines():
        words = shlex.split(line, comments=True) if not line.rstrip().endswith("\\") else []
        if not words:
            continue
        if words[0].upper() == "FROM":
            runtime = words[-2:] == ["AS", "runtime"]
        if not runtime:
            continue
        if words[0].upper() == "USER":
            return files, directories
        if words[0].upper() == "RUN" and words[1:3] == ["chmod", "0755"]:
            for destination in words[3:]:
                if destination in DIRECTORIES:
                    directories[destination] = 0o755
        if words[0].upper() != "COPY":
            continue
        args = words[1:]
        flags = []
        while args and args[0].startswith("--"):
            flags.append(args.pop(0))
        if len(args) < 2:
            continue
        mode_flags = [flag for flag in flags if flag.startswith("--chmod=")]
        mode = int(mode_flags[0].split("=", 1)[1], 8) if len(mode_flags) == 1 else None
        parent = str(Path(args[-1]))
        if parent in DIRECTORIES and mode is not None:
            directories[parent] = mode
        if any(flag.startswith("--from=") for flag in flags):
            continue
        for source in args[:-1]:
            destination = str(Path(args[-1]) / Path(source).name)
            if destination in REQUIRED:
                if destination in files:
                    raise ValueError("duplicate runtime documentation destination")
                files[destination] = mode
    raise ValueError("runtime USER boundary required")


class RuntimeDocumentModes(unittest.TestCase):
    def test_all_required_runtime_documents_have_explicit_readable_modes(self):
        files, directories = document_permissions(DOCKERFILE.read_text())
        self.assertEqual(set(files), REQUIRED)
        for destination, mode in files.items():
            with self.subTest(path=destination):
                self.assertEqual(mode, 0o644, "public notice mode must be independent of checkout umask")
        self.assertEqual(directories, dict.fromkeys(DIRECTORIES, 0o755))

    def test_check_detects_checkout_mode_inheritance(self):
        previous = DOCKERFILE.read_text().replace("COPY --chmod=0644 ", "COPY ")
        files, _ = document_permissions(previous)
        self.assertEqual(files, dict.fromkeys(REQUIRED))

    def test_copy_file_modes_also_require_directory_traversal_correction(self):
        previous = DOCKERFILE.read_text().replace(
            "RUN chmod 0755 /usr/share/doc/ironleaf /usr/share/doc/ironleaf/docs\n", "")
        files, directories = document_permissions(previous)
        self.assertEqual(files, dict.fromkeys(REQUIRED, 0o644))
        self.assertEqual(directories, dict.fromkeys(DIRECTORIES, 0o644))
        self.assertTrue(all(not mode & 0o001 for mode in directories.values()))

    def test_correction_must_follow_copies_and_precede_runtime_user(self):
        recipe = DOCKERFILE.read_text()
        correction = "RUN chmod 0755 /usr/share/doc/ironleaf /usr/share/doc/ironleaf/docs\n"
        without = recipe.replace(correction, "")
        for altered in (
            without.replace("COPY --chmod=0644 LICENSE", correction + "COPY --chmod=0644 LICENSE"),
            without.replace("USER 2626:2626\n", "USER 2626:2626\n" + correction),
        ):
            with self.subTest(recipe=altered):
                _, directories = document_permissions(altered)
                self.assertEqual(directories, dict.fromkeys(DIRECTORIES, 0o644))


if __name__ == "__main__":
    unittest.main()
