"""Generate bundle metadata, lay out the disk image, and inspect its contents."""

import hashlib
import json
import plistlib
import re
import subprocess
import sys
from pathlib import Path


ARCHITECTURES = {"x86_64": (10, 15), "arm64": (11, 0)}
APPS = {"Variax Workbench": ("variax-workbench-gui", "variax-workbench")}
BINARIES = {binary for names in APPS.values() for binary in names}
USB_SYMBOLS = ("libusb_open", "libusb_claim_interface", "libusb_interrupt_transfer")
ARTWORK_SOURCE = Path(__file__).resolve().parents[2] / "assets" / "ui"
BUNDLE_ARTWORK = Path("Contents/Resources/assets/ui")
ARTWORK_MANIFEST = "SHA256SUMS"
# Images loaded from disk by the Workbench shell and PODxt stage.
RUNTIME_ARTWORK = (
    "pod-farm/analog-delay.png",
    "pod-farm/facial-fuzz.png",
    "pod-farm/lux-spring.png",
    "pod-farm/sine-chorus.png",
    "pod-farm/stage-frame.png",
    "pod-farm/vetta-wah.png",
    "pod-farm/volume-pedal.png",
    "shell/podxt-live.png",
    "shell/variax.png",
    "shell/workbench-mark.png",
)


def approved_artwork():
    sources = (ARTWORK_SOURCE / "SOURCES.md").read_text(encoding="utf-8")
    approved = dict(re.findall(
        r"^\| `([^\n`]+\.png)` \| [^\n]* \| `([0-9a-f]{64})` \|$", sources, re.M
    ))
    missing = set(RUNTIME_ARTWORK) - approved.keys()
    if missing:
        raise ValueError(f"Runtime artwork missing from assets/ui/SOURCES.md: {sorted(missing)}")
    return {name: approved[name] for name in RUNTIME_ARTWORK}


def artwork_manifest(approved):
    return "".join(f"{digest}  {name}\n" for name, digest in approved.items()).encode("ascii")


def checked_artwork(path, digest):
    data = path.read_bytes()
    if hashlib.sha256(data).hexdigest() != digest:
        raise ValueError(f"Artwork checksum mismatch: {path}")
    return data


def stage_artwork(bundle):
    approved = approved_artwork()
    destination = Path(bundle) / BUNDLE_ARTWORK
    destination.mkdir(parents=True)
    for name, digest in approved.items():
        data = checked_artwork(ARTWORK_SOURCE / name, digest)
        path = destination / name
        path.parent.mkdir(exist_ok=True)
        with path.open("xb") as output:
            output.write(data)
    with (destination / ARTWORK_MANIFEST).open("xb") as output:
        output.write(artwork_manifest(approved))


def verify_artwork(bundle):
    approved = approved_artwork()
    root = Path(bundle) / BUNDLE_ARTWORK
    expected = {*approved, ARTWORK_MANIFEST}
    paths = list(root.rglob("*"))
    if any(path.is_symlink() for path in [root, *paths]):
        raise ValueError("Bundle artwork must not contain symbolic links")
    actual = {path.relative_to(root).as_posix() for path in paths if path.is_file()}
    if actual != expected:
        raise ValueError(f"Bundle artwork files differ: missing {sorted(expected - actual)}, "
                         f"unexpected {sorted(actual - expected)}")
    if (root / ARTWORK_MANIFEST).read_bytes() != artwork_manifest(approved):
        raise ValueError("Bundle artwork manifest differs from the approved checksums")
    for name, digest in approved.items():
        checked_artwork(root / name, digest)
    return len(approved)


def plist(path, title, binary, identifier, version):
    architecture_minimums = {
        arch: ".".join(map(str, minimum)) for arch, minimum in ARCHITECTURES.items()
    }
    with Path(path).open("wb") as output:
        plistlib.dump(
            {
                "CFBundleName": title,
                "CFBundleDisplayName": title,
                "CFBundleExecutable": binary,
                "CFBundleIdentifier": identifier,
                "CFBundleIconFile": "AppIcon.icns",
                "CFBundleInfoDictionaryVersion": "6.0",
                "CFBundlePackageType": "APPL",
                "CFBundleShortVersionString": version,
                "CFBundleVersion": version,
                "LSMinimumSystemVersion": architecture_minimums["x86_64"],
                "LSMinimumSystemVersionByArchitecture": architecture_minimums,
                "NSHighResolutionCapable": True,
            },
            output,
        )


def image(path, stage, background):
    from dmgbuild import build_dmg

    filenames = ["Variax Workbench.app", "How to open.txt"]
    build_dmg(
        path,
        "Variax Workbench",
        settings={
            "format": "UDZO",
            "filesystem": "HFS+",
            "files": [str(Path(stage) / name) for name in filenames],
            "symlinks": {"Applications": "/Applications"},
            "background": background,
            "window_rect": ((160, 160), (720, 420)),
            "icon_size": 80,
            "text_size": 14,
            "icon_locations": {
                "Variax Workbench.app": (150, 132),
                "Applications": (557, 204),
                "How to open.txt": (557, 327),
            },
        },
    )


def xcrun(*args):
    return subprocess.check_output(["xcrun", *args], text=True).rstrip()


def verify_load_commands(arch, vtool, otool):
    minimum = re.search(r"^\s*minos\s+(\d+\.\d+(?:\.\d+)?)\s*$", vtool, re.M)
    if minimum is None and "LC_VERSION_MIN_MACOSX" in vtool:
        minimum = re.search(r"^\s*version\s+(\d+\.\d+(?:\.\d+)?)\s*$", vtool, re.M)
    if minimum is None:
        raise ValueError(f"{arch}: no macOS deployment target in vtool output")
    version = tuple(map(int, minimum[1].split(".")))
    if version not in (ARCHITECTURES[arch], (*ARCHITECTURES[arch], 0)):
        raise ValueError(f"{arch}: unexpected minimum macOS version {minimum[1]}")

    loads = otool.splitlines()[1:]
    if not loads:
        raise ValueError(f"{arch}: no dylib load commands in otool output")
    for line in loads:
        path = line.strip().split(" (", 1)[0]
        if not path.startswith(("/usr/lib/", "/System/Library/")):
            raise ValueError(f"{arch}: non-system dylib {path}")
        if arch == "x86_64" and "/UniformTypeIdentifiers.framework/" in path:
            raise ValueError(f"{arch}: framework is unavailable on Catalina: {path}")


def build_usb_outputs(cargo_log):
    """Find the archive and shipped executables emitted by this Cargo invocation."""
    archives = set()
    binaries = {}
    for line in cargo_log.splitlines():
        row = json.loads(line)
        if row["reason"] == "build-script-executed":
            if "static=usb-vendored" in row["linked_libs"] and "libusb1-sys" in row["package_id"]:
                archives.add(Path(row["out_dir"], "libusb-vendored.a"))
        if row["reason"] == "compiler-artifact" and row["executable"]:
            target = row["target"]
            if "bin" in target["kind"] and target["name"] in BINARIES:
                binaries[target["name"]] = Path(row["executable"])
    if len(archives) != 1 or set(binaries) != BINARIES:
        raise ValueError("Cargo must report one static libusb archive and all shipped binaries")
    return archives.pop(), binaries


def require_defined_symbols(output, symbols):
    for symbol in symbols:
        if not re.search(rf"^\s*[0-9a-fA-F]+\s+[Tt]\s+_{symbol}\s*$", output, re.M):
            raise ValueError(f"missing defined Mach-O symbol _{symbol}")


def verify_usb_binary(arch, vtool, otool):
    verify_load_commands(arch, vtool, otool)
    for line in otool.splitlines()[1:]:
        path = line.strip().split(" (", 1)[0]
        if "libusb" in Path(path).name.lower():
            raise ValueError(f"{arch}: dynamically linked libusb {path}")


def verify_usb_archive(arch, log, release_dir):
    archive, binaries = build_usb_outputs(Path(log).read_text(encoding="utf-8"))
    for name, executable in binaries.items():
        if executable.resolve() != (Path(release_dir) / name).resolve():
            raise ValueError(f"{arch}: unexpected Cargo executable {executable}")
    if xcrun("lipo", "-archs", archive).split() != [arch]:
        raise ValueError(f"{archive}: expected one {arch} slice")
    require_defined_symbols(xcrun("nm", "-gU", archive), USB_SYMBOLS)
    print(f"{arch}: verified the Cargo-built static libusb archive and all executable paths")


def stage_executables(bundle, title, intel, arm):
    destination = Path(bundle) / "Contents" / "MacOS"
    destination.mkdir(parents=True, exist_ok=True)
    for binary in APPS[title]:
        path = destination / binary
        xcrun("lipo", "-create", Path(intel) / binary, Path(arm) / binary, "-output", path)
        path.chmod(0o755)


def verify_binary(bundle, binary, scratch, profile):
    executable = bundle / "Contents" / "MacOS" / binary
    if (executable.is_symlink() or not executable.is_file() or not executable.stat().st_size
            or executable.stat().st_mode & 0o111 == 0):
        raise ValueError(f"missing or invalid executable: {executable}")
    arches = xcrun("lipo", "-archs", executable).split()
    if sorted(arches) != sorted(ARCHITECTURES):
        raise ValueError(f"{binary}: expected two slices, got {arches}")
    for arch in ARCHITECTURES:
        thin = Path(scratch, f"{binary}-{arch}")
        xcrun("lipo", executable, "-thin", arch, "-output", thin)
        vtool = xcrun("vtool", "-show-build", thin)
        otool = xcrun("otool", "-L", thin)
        print(f"\n{binary} ({arch}): {thin.stat().st_size} bytes")
        print(f"vtool -show-build\n{vtool}\notool -L\n{otool}", flush=True)
        if profile == "owner-usb":
            verify_usb_binary(arch, vtool, otool)
            require_defined_symbols(xcrun("nm", "-gU", thin), USB_SYMBOLS)
            print(f"{binary} ({arch}): required libusb symbols are statically linked")
        else:
            verify_load_commands(arch, vtool, otool)


def verify(mount, scratch, dmg, profile="offline"):
    if Path(mount, "Rig Check.app").exists():
        raise ValueError("The retired Rig Check app is in the disk image.")
    for title, binaries in APPS.items():
        bundle = Path(mount, f"{title}.app")
        if title == "Variax Workbench":
            print(f"Workbench runtime artwork: verified {verify_artwork(bundle)} PNGs and SHA-256 manifest")
        for binary in binaries:
            verify_binary(bundle, binary, scratch, profile)
    print(f"\nDisk image: {Path(dmg).stat().st_size} bytes")


if __name__ == "__main__":
    commands = {"plist": plist, "artwork": stage_artwork, "image": image, "verify": verify,
                "verify-usb-archive": verify_usb_archive, "stage-executables": stage_executables}
    commands[sys.argv[1]](*sys.argv[2:])
