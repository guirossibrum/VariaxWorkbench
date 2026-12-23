import tempfile
import unittest
from pathlib import Path
from unittest.mock import MagicMock, patch
from zipfile import ZipFile

from build import smoke
import package
from package import (APPS, CONTENTS, CHECKSUMS, ZADIG_FILES, ZADIG_README, build_zip,
                     fetch_zadig, verify_zip, windows_imports)

from pe_fixture import executable, zadig_fixture

REVISION = "a" * 40
WINDOWS_FIELDS = ["Windows version: 10.0.26100", "Windows build: 26100", "Architecture: x86_64"]


class PackageTests(unittest.TestCase):
    def setUp(self):
        self.zadig, pins = zadig_fixture(package)
        pinned = patch.dict(ZADIG_FILES, pins)
        pinned.start()
        self.addCleanup(pinned.stop)

    def test_reads_normal_and_delayed_system_imports(self):
        self.assertEqual(
            windows_imports(executable(delay=b"OpenGL32.dll")),
            ["kernel32.dll", "opengl32.dll"],
        )

    def test_refuses_x86_signed_or_truncated_payloads(self):
        for data, reason in (
            (executable(machine=0x14C), "expected an x64"),
            (executable(signed=True), "expected an unsigned"),
            (executable()[:144], "truncated PE"),
        ):
            with self.subTest(reason=reason), self.assertRaisesRegex(ValueError, reason):
                windows_imports(data)

    def test_refuses_non_system_and_separate_runtime_imports(self):
        for kwargs in ({"dll": b"VCRUNTIME140.dll"}, {"delay": b"libusb-1.0.dll"}):
            with self.subTest(kwargs=kwargs), self.assertRaisesRegex(ValueError, "non-system DLL"):
                windows_imports(executable(**kwargs))

    def test_zip_contains_workbench_with_verified_checksums(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            for executable_name in APPS.values():
                (root / executable_name).write_bytes(executable())
            instructions = root / "How to open.txt"
            instructions.write_text("More info, then Run anyway.", encoding="utf-8")
            archive = root / "test.zip"
            detached = root / "test.zip.sha256"
            result = build_zip(archive, root, instructions, "Release target: x86_64-pc-windows-msvc",
                               self.zadig)
            self.assertIn("kernel32.dll", result)
            self.assertIn("SHA-256:", result)
            with ZipFile(archive) as bundle:
                self.assertEqual(bundle.namelist(), [*CONTENTS, CHECKSUMS])
                self.assertNotIn("Rig Check.exe", bundle.namelist())
            self.assertEqual(verify_zip(archive, detached), result)
            with self.assertRaises(FileExistsError):
                build_zip(archive, root, instructions, "unexpected overwrite", self.zadig)
            detached.write_text("bad detached digest", encoding="ascii")
            with self.assertRaisesRegex(ValueError, "invalid ZIP checksum"):
                verify_zip(archive, detached)


    def test_zip_ships_pinned_zadig_with_license_and_source(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            for executable_name in APPS.values():
                (root / executable_name).write_bytes(executable())
            instructions = root / "How to open.txt"
            instructions.write_text("Open the app.", encoding="utf-8")
            archive = root / "test.zip"
            build_zip(archive, root, instructions, "Release target: test", self.zadig)
            with ZipFile(archive) as bundle:
                for name, data in self.zadig.items():
                    self.assertEqual(bundle.read(name), data)
                notice = bundle.read(ZADIG_README).decode()
            self.assertIn("General\nPublic License version 3", notice)
            self.assertIn("SHA-256", notice)
            self.assertIn("github.com/pbatard/libwdi/tree/v1.5.1", notice)

            tampered = dict(self.zadig, **{"zadig/zadig-2.9.exe": b"changed"})
            with self.assertRaisesRegex(ValueError, "pinned upstream release"):
                build_zip(root / "other.zip", root, instructions, "x", tampered)

    def test_fetch_uses_verified_cache_and_refuses_a_changed_download(self):
        with tempfile.TemporaryDirectory() as tmp:
            cache = Path(tmp)
            for name, data in self.zadig.items():
                (cache / Path(name).name).write_bytes(data)
            with patch("urllib.request.urlopen") as download:
                self.assertEqual(fetch_zadig(cache), self.zadig)
                download.assert_not_called()

            (cache / "zadig-2.9.exe").unlink()
            response = MagicMock()
            response.__enter__.return_value.read.return_value = b"not the release"
            with patch("urllib.request.urlopen", return_value=response), \
                    self.assertRaisesRegex(ValueError, "pinned upstream release"):
                fetch_zadig(cache)
            self.assertFalse((cache / "zadig-2.9.exe").exists())
            self.assertFalse((cache / "zadig-2.9.exe.partial").exists())

    def test_workbench_smoke_and_retired_binary_absence(self):
        with tempfile.TemporaryDirectory() as directory:
            folder = Path(directory)
            env = {"VARIAX_BUILD_NUMBER": "468"}
            with patch("build.run", side_effect=["Variax Workbench (build 468)", "ERROR"]):
                self.assertIn("build 468", smoke(folder, folder, env))
            (folder / "Rig Check.exe").touch()
            with patch("build.run", side_effect=["Variax Workbench (build 468)", "ERROR"]):
                with self.assertRaisesRegex(ValueError, "retired Rig Check"):
                    smoke(folder, folder, env)


if __name__ == "__main__":
    unittest.main()
