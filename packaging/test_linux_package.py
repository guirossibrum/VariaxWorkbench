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
    if [[ "$1" != --bin ]]; then
        shift
        continue
    fi
    shift
    printf '%s\\n' '#!/usr/bin/env bash' \\
        '# Variax Workbench log default v1: ERROR' '# {revision}' \\
        'echo ERROR' > "$CARGO_TARGET_DIR/release/$1"
    shift
done
""",
            }
            for name, body in tools.items():
                tool = root / "bin" / name
                tool.write_text(f"#!/usr/bin/env bash\nset -euo pipefail\n{body}\n", encoding="utf-8")
                tool.chmod(0o755)

            target = root / "test-target"
            output = root / "linux-apps"
            result = subprocess.run(
                ["bash", REPO / "packaging/linux/build-apps.sh", revision, "offline", output],
                cwd=root,
                env={**os.environ, "PATH": f"{root / 'bin'}:{os.environ['PATH']}", "CARGO_TARGET_DIR": str(target)},
                text=True, capture_output=True,
            )
            self.assertEqual(result.returncode, 0, result.stderr + result.stdout)
            cli = output / "variax-workbench"
            self.assertTrue(cli.is_file())
            self.assertEqual(cli.stat().st_mode & 0o777, 0o755)
            self.assertEqual(cli.read_bytes(), (target / "release/variax-workbench").read_bytes())


if __name__ == "__main__":
    unittest.main()
