"""Offline release, packaging and permission checks using synthetic build inputs."""
import configparser
import json
from pathlib import Path
import shutil
import subprocess
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch

from flatpak import build

PACKAGING = Path(__file__).resolve().parent
SOURCE = PACKAGING.parent
RECIPE = PACKAGING / "flatpak" / f"{build.APP_ID}.json"
SHA = "f" * 40
COMPILER = f"rustc {build.RUST} (abcdef)\ncommit-hash: {'a' * 40}\n"
ELF = b"\x7fELF\x02\x01" + bytes(12) + b"\x3e\x00"


class RecipeTests(unittest.TestCase):
    def test_local_sources_and_narrow_permissions(self):
        recipe = json.loads(RECIPE.read_text())
        self.assertEqual(recipe["runtime"], "org.freedesktop.Platform")
        self.assertEqual(recipe["sdk"], "org.freedesktop.Sdk")
        self.assertEqual(recipe["runtime-version"], "25.08")
        self.assertEqual(set(recipe["finish-args"]), {
            "--require-version=1.16.0", "--share=ipc", "--socket=wayland",
            "--socket=fallback-x11", "--device=usb", "--device=dri",
            "--filesystem=xdg-documents/Rig Check:create",
            "--filesystem=xdg-documents/Variax Workbench:create",
            "--filesystem=xdg-run/variax-workbench-podxt-live.lock:ro",
            "--filesystem=xdg-run/variax-workbench-podxt-live.active.lock:ro",
        })
        self.assertEqual(recipe["build-options"], {"env": {"CARGO_NET_OFFLINE": "true"}})
        module, = recipe["modules"]
        self.assertEqual(module["build-commands"], ["bash packaging/flatpak/install.sh"])
        self.assertEqual(module["sources"], [
            {"type": "dir", "path": "source"},
            {"type": "dir", "path": "rust-toolchain", "dest": "rust-toolchain"},
        ])
        install = (PACKAGING / "flatpak/install.sh").read_text()
        self.assertIn("cargo\" build --offline --locked", install)
        self.assertIn(f"--features {','.join(build.FEATURES)}", install)
        self.assertEqual(build.FEATURES, ["gui", "pinned-math", "usb", "rusb/vendored"])
        self.assertIn('"$libexec/variax-workbench" math-profile > "$libexec/math-profile.txt"', install)

    def test_udev_rule_is_only_for_supported_line6_usb_devices(self):
        rules = (PACKAGING / "flatpak" / build.RULE).read_text().splitlines()[1:]
        self.assertEqual(
            rules, [
                'SUBSYSTEM=="usb", ENV{DEVTYPE}=="usb_device", '
                f'ATTR{{idVendor}}=="0e41", ATTR{{idProduct}}=="{product}", TAG+="uaccess"'
                for product in ("4650", "534d")
            ],
        )
        self.assertIn("0e41", (SOURCE / "docs/reference/linux-transport.md").read_text())

    def test_launcher_requires_both_regular_host_locks(self):
        # Exercise only the check. The packaged binary is absent in the fixture.
        launcher = PACKAGING / "flatpak/launch.sh"
        with TemporaryDirectory() as tmp:
            runtime = Path(tmp)
            (runtime / build.LOCKS[0]).touch()
            missing = subprocess.run(
                ["sh", launcher], env={"XDG_RUNTIME_DIR": str(runtime)}, capture_output=True, text=True,
            )
            self.assertEqual(missing.returncode, 1)
            self.assertIn("shared host rig locks", missing.stderr)
            (runtime / build.LOCKS[1]).symlink_to(build.LOCKS[0])
            symlink = subprocess.run(
                ["sh", launcher], env={"XDG_RUNTIME_DIR": str(runtime)}, capture_output=True, text=True,
            )
            self.assertEqual(symlink.returncode, 1)
            self.assertIn("shared host rig locks", symlink.stderr)

    def test_payload_validation_and_checksums(self):
        with TemporaryDirectory() as tmp:
            root = Path(tmp)
            tree = root / "tree"
            build_tree(tree)
            math_profile = build.verify_build(tree, "ERROR", SHA)
            self.assertEqual(math_profile, "pinned-glibc-corpus-v1")
            with self.assertRaisesRegex(ValueError, "compiled Workbench log default"):
                build.verify_build(tree, "TRACE", SHA)
            retired = tree / "files/bin/rig-check"
            retired.touch()
            with self.assertRaisesRegex(ValueError, "retired Rig Check"):
                build.verify_build(tree, "ERROR", SHA)
            retired.unlink()
            metadata = tree / "metadata"
            metadata.write_text(metadata.read_text().replace("dri;usb;", "all;"))
            with self.assertRaisesRegex(ValueError, "sandbox permissions"):
                build.verify_build(tree, "ERROR", SHA)

            delivery = root / "delivery"
            delivery.mkdir()
            (delivery / "package.flatpak").write_bytes(b"synthetic bundle")
            commits = {build.SDK: "b" * 64, build.RUNTIME: "c" * 64}
            build.save_metadata(delivery, SHA, 91, "public", commits, COMPILER, 17, "ERROR", math_profile)
            report = json.loads((delivery / "release-manifest.json").read_text())
            self.assertEqual(report["revision"], SHA)
            self.assertEqual(report["build_number"], 91)
            self.assertEqual(report["runtime_commits"], commits)
            self.assertEqual(report["targets"], [build.TARGET])
            self.assertEqual(report["math_profile"], "pinned-glibc-corpus-v1")
            self.assertEqual(report["features"], build.FEATURES)
            for line in (delivery / "SHA256SUMS").read_text().splitlines():
                digest, name = line.split("  ")
                self.assertEqual(digest, build.sha256(delivery / name))

    def test_payload_requires_pinned_math_for_both_profiles(self):
        with TemporaryDirectory() as tmp:
            tree = Path(tmp)
            for profile, (_, level) in build.PROFILES.items():
                with self.subTest(profile=profile):
                    build_tree(tree, level=level)
                    self.assertEqual(build.verify_build(tree, level, SHA), "pinned-glibc-corpus-v1")
                    receipt = tree / "files" / build.MATH_RECEIPT
                    for wrong in ("software-wide-v1/libm-0.2.16", "host-std-v1", ""):
                        receipt.write_text(wrong + "\n", encoding="ascii")
                        with self.assertRaisesRegex(ValueError, "Unexpected compiled Flatpak math profile"):
                            build.verify_build(tree, level, SHA)
                    receipt.unlink()
                    with self.assertRaises(FileNotFoundError):
                        build.verify_build(tree, level, SHA)

    @unittest.skipUnless(shutil.which("flatpak"), "Flatpak CLI unavailable")
    def test_flatpak_accepts_finish_args_and_exports_local_bundle(self):
        # Use a data-only fixture to exercise the actual Flatpak CLI.
        with TemporaryDirectory() as tmp:
            root = Path(tmp)
            tree = root / "tree"
            build_tree(tree, write_context=False)
            (tree / "var").mkdir()
            recipe = json.loads(RECIPE.read_text())
            subprocess.run(
                ["flatpak", "build-finish", "--no-exports", f"--command={build.BINARIES[0]}",
                 *recipe["finish-args"], tree],
                capture_output=True, check=True,
            )
            build.verify_build(tree, "ERROR", SHA)
            repo = root / "repo"
            bundle = root / "package.flatpak"
            for command in (
                ["flatpak", "build-export", "--arch=x86_64", "--timestamp=2026-11-29T00:00:00Z",
                 repo, tree, "stable"],
                ["flatpak", "build-bundle", "--arch=x86_64", repo, bundle, build.APP_ID, "stable"],
            ):
                subprocess.run(command, capture_output=True, check=True)
            self.assertGreater(bundle.stat().st_size, 0)


def build_tree(tree, write_context=True, level="ERROR"):
    files = tree / "files"
    for name in build.BINARIES:
        binary = files / "libexec/variax-workbench" / name
        binary.parent.mkdir(parents=True, exist_ok=True)
        binary.write_bytes(ELF + SHA.encode("ascii") + f"Variax Workbench log default v1: {level}\n".encode("ascii"))
        binary.chmod(0o755)
        launcher = files / "bin" / name
        launcher.parent.mkdir(parents=True, exist_ok=True)
        launcher.write_bytes(b"synthetic launcher")
        launcher.chmod(0o755)
    (files / build.MATH_RECEIPT).write_text("pinned-glibc-corpus-v1\n", encoding="ascii")
    for path in (
        f"share/applications/{build.APP_ID}.desktop",
        f"share/icons/hicolor/scalable/apps/{build.APP_ID}.svg",
        f"share/mime/packages/{build.APP_ID}.xml",
        f"share/variax-workbench/{build.RULE}",
        "libexec/variax-workbench/assets/ui/SOURCES.md",
    ):
        file = files / path
        file.parent.mkdir(parents=True, exist_ok=True)
        file.write_bytes(b"synthetic")
    config = configparser.ConfigParser()
    config["Application"] = {
        "name": build.APP_ID, "command": build.BINARIES[0],
        "runtime": f"{build.RUNTIME}/{build.ARCH}/{build.BRANCH}",
        "sdk": f"{build.SDK}/{build.ARCH}/{build.BRANCH}",
    }
    if write_context:
        config["Context"] = {field: ";".join(sorted(values)) + ";"
                             for field, values in build.CONTEXT.items()}
    with (tree / "metadata").open("w", encoding="utf-8") as stream:
        config.write(stream, space_around_delimiters=False)


class ReleaseTests(unittest.TestCase):
    def test_offline_release_pin_and_profile(self):
        with TemporaryDirectory() as tmp:
            root = Path(tmp)
            subprocess.run(["git", "init", "-q", "-b", "master", root], check=True)
            release = root / "packaging"
            (release / "flatpak").mkdir(parents=True)
            shutil.copy2(PACKAGING / "build-release.sh", release)
            (release / "flatpak/build.py").write_text(
                "import json, sys\nprint(json.dumps(sys.argv[1:]))\n", encoding="utf-8",
            )
            def git(*args):
                return subprocess.check_output(["git", "-C", root, *args], text=True).strip()

            git("add", ".")
            git("-c", "user.name=Test", "-c", "user.email=test@example.invalid",
                "-c", "commit.gpgsign=false", "commit", "-qm", "base")
            revision = git("rev-parse", "HEAD")
            git("update-ref", "refs/remotes/origin/master", revision)
            git("-c", "user.name=Test", "-c", "user.email=test@example.invalid",
                "-c", "commit.gpgsign=false", "commit", "--allow-empty", "-qm", "next")
            # No origin or gh is needed. Accidental fetch or dispatch fails.
            command = ["bash", release / "build-release.sh", "--flatpak"]
            for flags, profile in (([], "public"), (["--revision", revision,
                                                    "--flatpak-profile", "owner"], "owner")):
                result = subprocess.check_output([*command, *flags, "--output", "saved"],
                                                 cwd=root, text=True)
                self.assertEqual(json.loads(result.splitlines()[-1]),
                                 [str(root.resolve()), revision, "1", profile, str(root / "saved")])
            for flags in (["--alpha-number", "1"], ["--mac-host", "unused"],
                          ["--flatpak-profile", "other"]):
                result = subprocess.run([*command, *flags], cwd=root, capture_output=True)
                self.assertNotEqual(result.returncode, 0)

    def test_missing_inputs_reports_all_prerequisites_without_install(self):
        with patch.object(build.shutil, "which", side_effect=lambda name: f"/bin/{name}"
                          if name in ("flatpak", "git", "tar", "rustup") else None), \
             patch.object(build, "output", side_effect=["Flatpak 1.18.4", f"{build.RUST}-{build.TARGET}",
                                                        "/local/rust/bin/rustc"]), \
             patch.object(build.subprocess, "run", return_value=subprocess.CompletedProcess([], 1, "")) as invoked:
            with self.assertRaisesRegex(ValueError,
                r"org.freedesktop.Platform/x86_64/25.08, org.freedesktop.Sdk/x86_64/25.08, flatpak-builder"):
                build.prereqs()
            self.assertEqual([call.args[0][1] for call in invoked.call_args_list], ["info", "info"])


if __name__ == "__main__":
    unittest.main()
