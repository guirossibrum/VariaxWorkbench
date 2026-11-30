"""Exercise the Linux worker's staging with fake Cargo outputs."""
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import unittest


REPO = Path(__file__).resolve().parent.parent


@unittest.skipUnless(os.name == "posix" and shutil.which("flock"), "requires Linux worker tools")
class LinuxPackageTests(unittest.TestCase):
    def test_worker_requests_and_stages_executable_cli(self):
        revision = "a" * 40
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            for name in ("assets/ui/shell", "assets/ui/pod-farm", "docs/rig-check", "packaging", "bin"):
                (root / name).mkdir(parents=True)
            for name in ("catalogue", "coverage", "release-notes"):
                (root / f"docs/rig-check/{name}.md").touch()
            (root / "assets/ui/SOURCES.md").touch()
            shutil.copyfile(REPO / "packaging/log_default.py", root / "packaging/log_default.py")
            tools = {
                "uname": "echo Linux",
                "git": f'if [[ "$1" == rev-parse ]]; then echo {revision}; fi',
                "rustc": "echo 'host: x86_64-unknown-linux-gnu'",
                "cargo": f"""
mkdir -p "$CARGO_TARGET_DIR/release"
while (($#)); do
    case "$1" in
        --features)
            [[ "$2" == "$TEST_FEATURES" ]]
            shift 2
            ;;
        --bin)
            printf '%s\\n' '#!/usr/bin/env bash' \\
                "# Variax Workbench log default v1: $TEST_LEVEL" '# {revision}' \\
                'case "$1" in' \\
                "math-profile) echo $TEST_MATH_PROFILE ;;" \\
                "--log-default-level) echo $TEST_LEVEL ;;" \\
                '*) exit 2 ;; esac' > "$CARGO_TARGET_DIR/release/$2"
            shift 2
            ;;
        *) shift ;;
    esac
done
""",
            }
            for name, body in tools.items():
                tool = root / "bin" / name
                tool.write_text(f"#!/usr/bin/env bash\nset -euo pipefail\n{body}\n", encoding="utf-8")
                tool.chmod(0o755)

            for profile, features, level, math_profile in (
                ("offline", "gui,portable-math", "ERROR", "software-wide-v1/libm-0.2.16"),
                ("owner-usb", "gui,pinned-math,usb", "TRACE", "pinned-glibc-corpus-v1"),
            ):
                with self.subTest(profile=profile):
                    target = root / f"test-target-{profile}"
                    output = root / f"linux-apps-{profile}"
                    result = subprocess.run(
                        ["bash", REPO / "packaging/linux/build-apps.sh", revision, profile, output],
                        cwd=root,
                        env={
                            **os.environ, "PATH": f"{root / 'bin'}:{os.environ['PATH']}",
                            "CARGO_TARGET_DIR": str(target), "TEST_FEATURES": features,
                            "TEST_LEVEL": level, "TEST_MATH_PROFILE": math_profile,
                        },
                        text=True, capture_output=True,
                    )
                    self.assertEqual(result.returncode, 0, result.stderr + result.stdout)
                    cli = output / "variax-workbench"
                    self.assertTrue(cli.is_file())
                    self.assertEqual(cli.stat().st_mode & 0o777, 0o755)
                    self.assertEqual(cli.read_bytes(), (target / "release/variax-workbench").read_bytes())
                    report = (output / "verification.txt").read_text(encoding="utf-8").splitlines()
                    self.assertIn(f"Profile {profile} ({features})", report)
                    self.assertIn(f"Math profile {math_profile}", report)


if __name__ == "__main__":
    unittest.main()
