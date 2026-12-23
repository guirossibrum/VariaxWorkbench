#!/usr/bin/env python3
"""Build, verify and package the unsigned Windows x64 offline alpha."""

import argparse
import os
import re
import subprocess
import sys
from pathlib import Path
from tempfile import TemporaryDirectory

from package import APPS, build_zip

# The verification helpers are shared by the native and cross-build workers.
sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from log_default import REPORT_PREFIX, verify_executable

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent.parent
TARGET = "x86_64-pc-windows-msvc"
TOOLCHAIN = "1.99.1"
FEATURES = "gui,portable-math"


def run(*args, env, cwd=ROOT, input_text=None):
    result = subprocess.run(
        args, env=env, cwd=cwd, encoding="utf-8", errors="replace",
        input=input_text, stdout=subprocess.PIPE, stderr=subprocess.STDOUT,
        timeout=90,
    )
    if result.returncode:
        raise RuntimeError(f"{args[0]} exited with {result.returncode}\n{result.stdout}")
    return result.stdout


def require(text, *markers):
    for marker in markers:
        if marker not in text:
            raise ValueError(f"Missing smoke evidence {marker!r}\n{text}")


def smoke(extracted, scratch, env):
    env = dict(env, XDG_DATA_HOME=str(scratch / "xdg-data"),
               VARIAX_WORKBENCH_DATA_DIR=str(scratch / "workbench-data"))
    workbench = str(extracted / "Variax Workbench.exe")
    version = run(workbench, "--version", env=env, cwd=extracted).strip()
    require(version, "Variax Workbench")
    if number := env.get("VARIAX_BUILD_NUMBER"):
        require(version, f"(build {number})")
    if run(workbench, "--log-default-level", env=env, cwd=extracted).strip() != "ERROR":
        raise ValueError("Packaged public Workbench must default to ERROR.")
    if (extracted / "Rig Check.exe").exists():
        raise ValueError("The retired Rig Check executable is in the package.")
    return f"{version}\n"


def main():
    from zipfile import ZipFile

    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path, nargs="?", default=ROOT / "dist" / "windows")
    args = parser.parse_args()
    if sys.platform != "win32":
        parser.error("Run this script on x64 Windows with Rust and Visual Studio C++ build tools.")

    env = dict(os.environ, RUSTUP_TOOLCHAIN=TOOLCHAIN)
    version = re.search(r'^version = "(\d+\.\d+\.\d+)"$', (ROOT / "Cargo.toml").read_text(encoding="utf-8"), re.M)[1]
    commit = run("git", "rev-parse", "HEAD", env=env).strip()
    rustc = run("rustc", "-vV", env=env).strip()
    require(rustc, f"host: {TARGET}")
    target_dir = (ROOT / env.get("CARGO_TARGET_DIR", "target")).resolve()
    env.update(CARGO_TARGET_DIR=str(target_dir), RUSTFLAGS="-C target-feature=+crt-static",
               VARIAX_BUILD_REVISION=commit, VARIAX_LOG_PROFILE="v1")
    env.pop("CARGO_ENCODED_RUSTFLAGS", None)
    subprocess.run(
        ["cargo", "build", "--locked", "--release", "--target", TARGET,
         "--no-default-features", "--features", FEATURES,
         *(arg for exe in APPS.values() for arg in ("--bin", Path(exe).stem))],
        env=env, cwd=ROOT, check=True,
    )

    output = args.output.resolve()
    output.mkdir(parents=True, exist_ok=True)
    with TemporaryDirectory(prefix=".build-", dir=output) as work:
        scratch = Path(work)
        stage = scratch / "package"
        stage.mkdir()
        archive = stage / f"Variax-Workbench-{version}-windows-x64.zip"
        build_info = (
            f"Commit: {commit}\nRelease target: {TARGET}\nFeatures: {FEATURES}\n"
            f"Static C runtime\n{rustc}"
        )
        if number := env.get("VARIAX_BUILD_NUMBER"):
            build_info += f"\nBuild number {number}"
        binary_dir = target_dir / TARGET / "release"
        level = verify_executable((binary_dir / APPS["Variax Workbench.exe"]).read_bytes(), "ERROR")
        build_info += "\n" + REPORT_PREFIX + level
        verification = build_zip(
            archive, binary_dir, HERE / "How to open.txt", build_info
        )
        extracted = scratch / "extracted"
        with ZipFile(archive) as bundle:
            bundle.extractall(extracted)
        verification += "\nPackaged executable smoke checks\n" + smoke(extracted, scratch, env)
        (stage / "verification.txt").write_text(verification, encoding="utf-8")
        destination = output / f"{version}-{commit[:8]}-{scratch.name.removeprefix('.build-')}"
        if destination.exists():
            raise FileExistsError(destination)
        stage.rename(destination)
        print(verification)
        print(f"Package and verification report: {destination}")


if __name__ == "__main__":
    main()
