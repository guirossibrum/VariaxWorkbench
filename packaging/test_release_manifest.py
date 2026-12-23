"""Offline release-set checks. Packages in these fixtures are synthetic."""
import json
import subprocess
import sys
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest

from log_default import REPORT_PREFIX, verify_executable, verify_report
from release_manifest import (
    OWNER_DMG, PINNED_MATH_PROFILE, PROFILES, TARGET_MARKERS, record, sha256, verify,
    verify_owner_delivery,
)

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

    def test_owner_delivery_verifies_both_linux_guide_files(self):
        guides = ("owner-checks.sh", "switch-state.md")
        files = {
            "REVISION": (REVISION + "\n").encode(),
            "BUILD_NUMBER": (BUILD_NUMBER + "\n").encode(),
            "linux/variax-workbench-gui": b"Variax Workbench log default v1: TRACE\n",
            f"macos/{OWNER_DMG}": b"owner DMG fixture",
        }
        for name in ("variax-workbench", "assets/ui/SOURCES.md",
                     "assets/ui/shell/test.png", "assets/ui/pod-farm/test.png", *guides):
            files[f"linux/{name}"] = b"owner package fixture"
        for name, payload in files.items():
            path = self.directory / name
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_bytes(payload)
        (self.directory / "linux/variax-workbench").chmod(0o755)

        for platform in ("linux", "macos"):
            lines = [
                f"Commit {REVISION}", f"Build number {BUILD_NUMBER}",
                "Profile owner-usb (gui,pinned-math,usb)", f"Math profile {PINNED_MATH_PROFILE}",
                *TARGET_MARKERS[platform], REPORT_PREFIX + "TRACE",
            ]
            if platform == "macos":
                lines.append(f"Package SHA-256 {sha256(self.directory / platform / OWNER_DMG)}")
            name = f"{platform}/verification.txt"
            files[name] = ("\n".join(lines) + "\n").encode()
            (self.directory / name).write_bytes(files[name])
        (self.directory / "SHA256SUMS").write_text("".join(
            f"{sha256(self.directory / name)}  {name}\n" for name in files
        ), encoding="utf-8")

        result = verify_owner_delivery(self.directory, REVISION, BUILD_NUMBER, run_id="1", require_guides=True)
        linux = result["platforms"]["linux"]["files"]
        for name in guides:
            self.assertEqual(linux[name], sha256(self.directory / "linux" / name))

        guide = self.directory / "linux/switch-state.md"
        guide.write_bytes(b"changed after checksums")
        with self.assertRaisesRegex(ValueError, "SHA256SUMS does not match"):
            verify_owner_delivery(self.directory, REVISION, BUILD_NUMBER, run_id="1", require_guides=True)
        guide.unlink()
        with self.assertRaisesRegex(ValueError, "missing or invalid switch-state.md"):
            verify_owner_delivery(self.directory, REVISION, BUILD_NUMBER, run_id="1", require_guides=True)

        (self.directory / "linux/owner-checks.sh").unlink()
        checksums = self.directory / "SHA256SUMS"
        checksums.write_text("".join(
            line for line in checksums.read_text(encoding="utf-8").splitlines(keepends=True)
            if not any(line.endswith(f"  linux/{name}\n") for name in guides)
        ), encoding="utf-8")
        with self.assertRaisesRegex(ValueError, "missing or invalid owner-checks.sh"):
            verify_owner_delivery(self.directory, REVISION, BUILD_NUMBER, run_id="1", require_guides=True)
        legacy = verify_owner_delivery(self.directory, REVISION, BUILD_NUMBER, run_id="1", require_guides=False)
        self.assertTrue(set(guides).isdisjoint(legacy["platforms"]["linux"]["files"]))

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
