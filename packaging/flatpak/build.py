"""Build and verify a local Flatpak from one committed source tree."""
import argparse
from configparser import ConfigParser
from datetime import datetime, timezone
import hashlib
import json
import os
from pathlib import Path
import platform
import re
import shutil
import subprocess
import sys
from tempfile import TemporaryDirectory

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
from log_default import REPORT_PREFIX, verify_executable
from release_manifest import PINNED_MATH_PROFILE

APP_ID = "io.github.guirossibrum.VariaxWorkbench"
ARCH = "x86_64"
TARGET = "x86_64-unknown-linux-gnu"
RUNTIME = "org.freedesktop.Platform"
SDK = "org.freedesktop.Sdk"
BRANCH = "25.08"
RUST = "1.99.1"
MIN_FLATPAK = "1.16.0"
FEATURES = ["gui", "pinned-math", "usb", "rusb/vendored"]
MATH_RECEIPT = "libexec/variax-workbench/math-profile.txt"
BINARIES = ("variax-workbench-gui", "variax-workbench")
LOCKS = ("variax-workbench-podxt-live.lock", "variax-workbench-podxt-live.active.lock")
RULE = "70-variax-workbench.rules"
RECIPE = f"packaging/flatpak/{APP_ID}.json"
PROFILES = {"public": ("v1", "ERROR"), "owner": ("owner", "TRACE")}
CONTEXT = {
    "shared": {"ipc"},
    "sockets": {"wayland", "fallback-x11"},
    "devices": {"dri", "usb"},
    "filesystems": {
        "xdg-documents/Rig Check:create",
        "xdg-documents/Variax Workbench:create",
        *(f"xdg-run/{name}:ro" for name in LOCKS),
    },
}


def run(*args, **kwargs):
    return subprocess.run(args, check=True, **kwargs)


def output(*args, **kwargs):
    return run(*args, stdout=subprocess.PIPE, text=True, **kwargs).stdout.strip()


def prereqs():
    missing = []
    commits = {}
    if shutil.which("flatpak"):
        version = output("flatpak", "--version")
        match = re.fullmatch(r"Flatpak (\d+)\.(\d+)\.(\d+).*", version)
        if not match or tuple(map(int, match.groups())) < (1, 16, 0):
            missing.append(f"flatpak {MIN_FLATPAK} or later")
        for item in (RUNTIME, SDK):
            result = subprocess.run(
                ["flatpak", "info", f"--arch={ARCH}", "--show-commit", item, BRANCH],
                capture_output=True, text=True,
            )
            if result.returncode or not re.fullmatch("[0-9a-f]{64}", result.stdout.strip()):
                missing.append(f"{item}/{ARCH}/{BRANCH}")
            else:
                commits[item] = result.stdout.strip()
    else:
        missing.extend([f"flatpak {MIN_FLATPAK} or later", f"{RUNTIME}/{ARCH}/{BRANCH}",
                        f"{SDK}/{ARCH}/{BRANCH}"])
    for tool in ("flatpak-builder", "git", "tar", "rustup"):
        if not shutil.which(tool):
            missing.append(tool)
    toolchain = None
    if shutil.which("rustup"):
        installed = {line.split()[0] for line in output("rustup", "toolchain", "list").splitlines()}
        if f"{RUST}-{TARGET}" in installed:
            compiler = Path(output("rustup", "which", "--toolchain", RUST, "rustc"))
            toolchain = compiler.parent.parent
        else:
            missing.append(f"Rust {RUST}-{TARGET}")
    if missing:
        raise ValueError("Missing local build inputs: " + ", ".join(missing))
    return commits, toolchain


def load_recipe(repo, revision):
    try:
        recipe = json.loads(output("git", "-C", repo, "show", f"{revision}:{RECIPE}"))
    except subprocess.CalledProcessError as error:
        raise ValueError("Select a revision that contains the Flatpak recipe.") from error
    expected = {
        "id": APP_ID, "runtime": RUNTIME, "sdk": SDK, "runtime-version": BRANCH,
        "command": BINARIES[0], "branch": "stable",
    }
    if any(recipe.get(field) != value for field, value in expected.items()):
        raise ValueError("The pinned recipe has unexpected Flatpak identity or runtime inputs.")
    return recipe


def archive_source(repo, revision, stage):
    source = stage / "source"
    source.mkdir()
    tarball = stage / "source.tar"
    run("git", "-C", repo, "archive", "--format=tar", "-o", tarball, revision)
    run("tar", "-xf", tarball, "-C", source)
    tarball.unlink()
    return source


def stage_rust(source, stage, toolchain):
    rustc = toolchain / "bin/rustc"
    cargo = toolchain / "bin/cargo"
    version = output(rustc, "--version", "--verbose")
    if f"release: {RUST}" not in version.splitlines() or f"host: {TARGET}" not in version.splitlines():
        raise ValueError("Installed Rust toolchain does not match the package target and version.")
    config = output(cargo, "vendor", "--offline", "--locked", "--versioned-dirs", "vendor", cwd=source)
    with (source / ".cargo/config.toml").open("a", encoding="utf-8") as handle:
        handle.write("\n" + config + "\n")
    rust_input = stage / "rust-toolchain"
    (rust_input / "bin").mkdir(parents=True)
    for executable in (rustc, cargo):
        shutil.copy2(executable, rust_input / "bin" / executable.name)
    shutil.copytree(toolchain / "lib", rust_input / "lib", symlinks=True)
    return version


def verify_build(build_dir, level, revision):
    metadata = ConfigParser(interpolation=None)
    metadata.read(build_dir / "metadata", encoding="utf-8")
    app = metadata["Application"]
    for field, value in {
        "name": APP_ID, "command": BINARIES[0],
        "runtime": f"{RUNTIME}/{ARCH}/{BRANCH}", "sdk": f"{SDK}/{ARCH}/{BRANCH}",
    }.items():
        if app.get(field) != value:
            raise ValueError(f"Unexpected Flatpak application metadata field {field}.")
    context = {key: set(value.rstrip(";").split(";")) for key, value in metadata["Context"].items()}
    if context != CONTEXT:
        raise ValueError(f"Unexpected Flatpak sandbox permissions: {context}")
    files = build_dir / "files"
    if any((files / directory / "rig-check").exists()
           for directory in ("bin", "libexec/variax-workbench")):
        raise ValueError("The retired Rig Check executable is in the Flatpak.")
    math_profile = (files / MATH_RECEIPT).read_text(encoding="ascii").strip()
    if math_profile != PINNED_MATH_PROFILE:
        raise ValueError(f"Unexpected compiled Flatpak math profile: {math_profile}")
    for name in BINARIES:
        launcher = files / "bin" / name
        binary = files / "libexec/variax-workbench" / name
        if not launcher.is_file() or not os.access(launcher, os.X_OK) or not os.access(binary, os.X_OK):
            raise ValueError(f"Missing Flatpak executable or launcher {name}.")
        with binary.open("rb") as stream:
            header = stream.read(20)
        if len(header) < 20 or header[:6] != b"\x7fELF\x02\x01" or header[18:20] != b"\x3e\x00":
            raise ValueError(f"Expected x86-64 ELF executable {name}.")
        if name == BINARIES[0]:
            payload = binary.read_bytes()
            verify_executable(payload, level)
            if revision.encode("ascii") not in payload:
                raise ValueError("Workbench does not embed the pinned revision.")
    for relative in (
        f"share/applications/{APP_ID}.desktop",
        f"share/icons/hicolor/scalable/apps/{APP_ID}.svg",
        f"share/mime/packages/{APP_ID}.xml",
        f"share/variax-workbench/{RULE}",
        "libexec/variax-workbench/assets/ui/SOURCES.md",
    ):
        if not (files / relative).stat().st_size:
            raise ValueError(f"Flatpak package file is empty: {relative}")
    return math_profile


def sha256(path):
    with path.open("rb") as stream:
        return hashlib.file_digest(stream, "sha256").hexdigest()


def save_metadata(delivery, revision, number, profile, runtimes, compiler, epoch, level, math_profile):
    (delivery / "REVISION").write_text(revision + "\n", encoding="ascii")
    (delivery / "BUILD_NUMBER").write_text(str(number) + "\n", encoding="ascii")
    hashes = {path.name: sha256(path) for path in sorted(delivery.iterdir())}
    manifest = {
        "revision": revision, "build_number": number, "format": "flatpak",
        "app_id": APP_ID, "profile": profile, "default_log_level": level,
        "math_profile": math_profile,
        "targets": [TARGET], "features": FEATURES, "runtime_branch": BRANCH,
        "runtime_commits": runtimes, "rustc": compiler.splitlines()[0],
        "rustc_commit": next(line.split()[1] for line in compiler.splitlines() if line.startswith("commit-hash: ")),
        "source_date_epoch": epoch, "files": hashes,
    }
    paths = delivery / "release-manifest.json"
    paths.write_text(json.dumps(manifest, indent=2, sort_keys=True) + "\n", encoding="utf-8")
    hashes[paths.name] = sha256(paths)
    (delivery / "SHA256SUMS").write_text(
        "".join(f"{digest}  {name}\n" for name, digest in sorted(hashes.items())),
        encoding="ascii",
    )


def build(repo, revision, number, profile, destination):
    if platform.system() != "Linux" or platform.machine() != ARCH:
        raise ValueError(f"Build Flatpak on {ARCH} Linux.")
    if not re.fullmatch("[0-9a-f]{40}", revision) or number < 1:
        raise ValueError("Expected a full commit SHA and positive build number.")
    recipe = load_recipe(repo, revision)
    commits, toolchain = prereqs()
    epoch = int(output("git", "-C", repo, "show", "-s", "--format=%ct", revision))
    timestamp = datetime.fromtimestamp(epoch, timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
    log_profile, level = PROFILES[profile]
    destination.mkdir(parents=True, exist_ok=True)
    with TemporaryDirectory(prefix=".flatpak-", dir=destination) as scratch:
        stage = Path(scratch)
        source = archive_source(repo, revision, stage)
        compiler = stage_rust(source, stage, toolchain)
        recipe["build-options"]["env"].update(
            VARIAX_BUILD_NUMBER=str(number), VARIAX_LOG_PROFILE=log_profile,
            VARIAX_BUILD_REVISION=revision, SOURCE_DATE_EPOCH=str(epoch),
        )
        manifest = stage / f"{APP_ID}.json"
        manifest.write_text(json.dumps(recipe, indent=2) + "\n", encoding="utf-8")
        tree = stage / "build"
        run("flatpak-builder", "--sandbox", "--disable-download", "--disable-updates",
            f"--arch={ARCH}", f"--state-dir={stage / 'state'}", tree, manifest, cwd=stage)
        if prereqs()[0] != commits:
            raise ValueError("Flatpak SDK or platform changed during the build.")
        math_profile = verify_build(tree, level, revision)
        export = stage / "repo"
        run("flatpak", "build-export", f"--arch={ARCH}", f"--timestamp={timestamp}",
            export, tree, recipe["branch"])
        delivery = stage / "delivery"
        delivery.mkdir()
        bundle = delivery / f"{APP_ID}.flatpak"
        run("flatpak", "build-bundle", f"--arch={ARCH}", export, bundle, APP_ID, recipe["branch"])
        if not bundle.stat().st_size:
            raise ValueError("Flatpak export produced an empty bundle.")
        shutil.copy2(manifest, delivery)
        shutil.copy2(tree / "metadata", delivery / "flatpak-metadata")
        shutil.copy2(source / "packaging/flatpak" / RULE, delivery)
        (delivery / "verification.txt").write_text(
            f"Commit {revision}\nBuild number {number}\nProfile {profile} ({','.join(FEATURES)})\n"
            f"Target {TARGET}\n{REPORT_PREFIX}{level}\nMath profile {math_profile}\n", encoding="ascii",
        )
        save_metadata(delivery, revision, number, profile, commits, compiler, epoch, level, math_profile)
        package = destination / f"variax-workbench-flatpak-{profile}-build-{number}-{revision[:8]}-{stage.name.removeprefix('.flatpak-')}"
        run("mv", "-T", "--no-clobber", delivery, package)
        if delivery.exists():
            raise ValueError(f"Package destination already exists: {package}")
    print(package)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("repo", type=Path)
    parser.add_argument("revision")
    parser.add_argument("build_number", type=int)
    parser.add_argument("profile", choices=PROFILES)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    try:
        build(args.repo.resolve(), args.revision, args.build_number, args.profile, args.output.resolve())
    except (OSError, ValueError, KeyError, subprocess.CalledProcessError) as error:
        parser.exit(1, f"Flatpak build failed: {error}\n")
