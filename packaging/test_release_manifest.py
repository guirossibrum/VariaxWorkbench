"""Offline release-set checks. Packages in these fixtures are synthetic."""
import json
import subprocess
import sys
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest

from log_default import REPORT_PREFIX, verify_executable, verify_report
from release_manifest import PINNED_MATH_PROFILE, PROFILES, TARGET_MARKERS, record, sha256, verify

REVISION = "a" * 40
OTHER = "b" * 40
BUILD_NUMBER = "42"
NAMES = {"linux": "linux.tar.gz", "macos": "mac.dmg", "windows": "windows.zip"}


class ReleaseManifestTests(unittest.TestCase):
    def setUp(self):
        scratch = TemporaryDirectory()
        self.addCleanup(scratch.cleanup)
        self.directory = Path(scratch.name)
        for platform, filename in NAMES.items():
            worker = self.directory / platform
            worker.mkdir()
            (worker / filename).write_bytes(b"native package fixture")
            prefix = "Commit: " if platform == "windows" else "Commit "
            digest = sha256(worker / filename)
            native = f"SHA-256: {digest}  {filename}" if platform == "windows" else f"Package SHA-256 {digest}"
            lines = (prefix + REVISION, f"Build number {BUILD_NUMBER}", PROFILES[platform],
                     *TARGET_MARKERS[platform], native, REPORT_PREFIX + "ERROR")
            if platform == "linux":
                lines += (f"Math profile {PINNED_MATH_PROFILE}",)
            (worker / f"{platform}-verification.txt").write_text("\n".join(lines), encoding="utf-8")
            manifest = record(worker, platform, REVISION, BUILD_NUMBER)
            (worker / "manifest.json").write_text(json.dumps(manifest), encoding="utf-8")

    def test_all_platforms_must_match(self):
        result = verify(self.directory, REVISION, BUILD_NUMBER)
        self.assertEqual(result["revision"], REVISION)
        self.assertEqual(result["build_number"], int(BUILD_NUMBER))
        self.assertEqual(set(result["platforms"]), set(NAMES))
        for worker in result["platforms"].values():
            self.assertEqual(worker["default_log_level"], "ERROR")
        linux = result["platforms"]["linux"]
        self.assertEqual(linux["features"], ["gui", "pinned-math"])
        self.assertEqual(linux["math_profile"], "pinned-glibc-corpus-v1")

    def test_public_linux_requires_pinned_compiled_math(self):
        report = self.directory / "linux/linux-verification.txt"
        original = report.read_text(encoding="utf-8")
        for wrong in ("host-std-v1", "software-wide-v1/libm-0.2.16", ""):
            with self.subTest(wrong=wrong):
                report.write_text(original.replace(PINNED_MATH_PROFILE, wrong), encoding="utf-8")
                with self.assertRaisesRegex(ValueError, "expected compiled math profile"):
                    verify(self.directory, REVISION, BUILD_NUMBER)

    def test_wrong_or_ambiguous_compiled_level_fails_both_profiles(self):
        for expected, wrong in (("TRACE", "ERROR"), ("ERROR", "WARN")):
            marker = f"Variax Workbench log default v1: {expected}\n".encode()
            report = REPORT_PREFIX + expected
            with self.subTest(expected=expected):
                self.assertEqual(verify_executable(b"PE" + marker, expected), expected)
                self.assertEqual(verify_report([report], expected), expected)
                for contents in (b"no marker", marker * 2, marker.replace(expected.encode(), wrong.encode())):
                    with self.assertRaisesRegex(ValueError, "compiled Workbench log default"):
                        verify_executable(contents, expected)
                for lines in ([], [report, report], [REPORT_PREFIX + wrong]):
                    with self.assertRaisesRegex(ValueError, "default log level"):
                        verify_report(lines, expected)

    def test_public_reports_require_error_on_every_platform(self):
        for platform in NAMES:
            report = self.directory / platform / f"{platform}-verification.txt"
            original = report.read_text(encoding="utf-8")
            for wrong in ("TRACE", "DEBUG", "INFO", "WARN", "CRITICAL"):
                with self.subTest(platform=platform, level=wrong):
                    report.write_text(original.replace("level: ERROR", f"level: {wrong}"),
                                      encoding="utf-8")
                    with self.assertRaisesRegex(ValueError, "log level of ERROR"):
                        verify(self.directory, REVISION, BUILD_NUMBER)
            report.write_text(original, encoding="utf-8")

    def test_public_marker_cli_checks_every_thin_executable(self):
        marker = b"Variax Workbench log default v1: ERROR\n"
        first = self.directory / "arm64-workbench"
        second = self.directory / "x86_64-workbench"
        first.write_bytes(marker)
        second.write_bytes(marker)
        verifier = Path(__file__).with_name("log_default.py")
        command = [sys.executable, "-I", verifier, "ERROR", first, second]
        good = subprocess.run(command, capture_output=True, text=True, check=True)
        self.assertEqual(good.stdout, REPORT_PREFIX + "ERROR\n")
        for wrong in (b"TRACE", b"DEBUG", b"INFO", b"WARN", b"CRITICAL"):
            with self.subTest(level=wrong):
                second.write_bytes(marker.replace(b"ERROR", wrong))
                bad = subprocess.run(command, capture_output=True, text=True)
                self.assertEqual(bad.returncode, 1)
                self.assertIn("compiled Workbench log default of ERROR", bad.stderr)

    def test_mismatched_revision_is_rejected(self):
        report = self.directory / "macos" / "macos-verification.txt"
        report.write_text(report.read_text(encoding="utf-8").replace(REVISION, OTHER), encoding="utf-8")
        with self.assertRaisesRegex(ValueError, "pinned commit"):
            verify(self.directory, REVISION, BUILD_NUMBER)

    def test_mismatched_build_number_is_rejected(self):
        report = self.directory / "macos" / "macos-verification.txt"
        report.write_text(report.read_text(encoding="utf-8").replace("Build number 42", "Build number 43"),
                          encoding="utf-8")
        with self.assertRaisesRegex(ValueError, "does not identify build 42"):
            verify(self.directory, REVISION, BUILD_NUMBER)

    def test_missing_package_is_rejected(self):
        (self.directory / "windows" / NAMES["windows"]).unlink()
        with self.assertRaisesRegex(ValueError, "expected exactly one"):
            verify(self.directory, REVISION, BUILD_NUMBER)

    def test_mismatched_profile_or_target_is_rejected(self):
        worker = self.directory / "linux"
        report = worker / "linux-verification.txt"
        original = report.read_text(encoding="utf-8")
        report.write_text(original.replace("offline", "owner-usb"), encoding="utf-8")
        with self.assertRaisesRegex(ValueError, "unexpected build profile"):
            verify(self.directory, REVISION, BUILD_NUMBER)
        report.write_text(original.replace("linux-gnu", "linux-gnu-other"), encoding="utf-8")
        with self.assertRaisesRegex(ValueError, "missing target metadata"):
            verify(self.directory, REVISION, BUILD_NUMBER)

    def test_changed_package_is_rejected(self):
        (self.directory / "linux" / NAMES["linux"]).write_bytes(b"changed")
        with self.assertRaisesRegex(ValueError, "differs from native verification"):
            verify(self.directory, REVISION, BUILD_NUMBER)

    def test_replaced_package_before_worker_record_is_rejected(self):
        for platform, filename in NAMES.items():
            with self.subTest(platform=platform):
                worker = self.directory / platform
                (worker / filename).write_bytes(b"wrong package")
                with self.assertRaisesRegex(ValueError, "differs from native verification"):
                    record(worker, platform, REVISION, BUILD_NUMBER)

    def test_second_reported_revision_is_rejected(self):
        report = self.directory / "linux" / "linux-verification.txt"
        with report.open("a", encoding="utf-8") as stream:
            stream.write(f"\nCommit {OTHER}\n")
        with self.assertRaisesRegex(ValueError, "pinned commit"):
            verify(self.directory, REVISION, BUILD_NUMBER)


if __name__ == "__main__":
    unittest.main()
