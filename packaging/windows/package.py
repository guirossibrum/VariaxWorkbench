"""Verify unsigned x64 Windows executables and assemble the offline ZIP."""

import hashlib
import os
import re
import struct
import urllib.request
from pathlib import Path
from zipfile import ZIP_DEFLATED, ZipFile

APPS = {
    "Variax Workbench.exe": "variax-workbench-gui.exe",
    "Rig Check.exe": "rig-check.exe",
}
# Zadig, the GPLv3 WinUSB installer by Akeo Consulting, ships unchanged so the
# app's driver setup needs no extra download (owner decision 2026-12-22, #646).
# Each file is pinned to its upstream release; a changed byte stops the build.
ZADIG_SOURCE = "https://github.com/pbatard/libwdi/tree/v1.5.1"
ZADIG_FILES = {
    "zadig/zadig-2.9.exe": (
        "4ecaa95df3da3621486a043aef8b3050b8bafe7c901402871e816229ef82039b",
        "https://github.com/pbatard/libwdi/releases/download/v1.5.1/zadig-2.9.exe",
    ),
    "zadig/COPYING.txt": (
        "8ceb4b9ee5adedde47b31e975c1d90c73ad27b6b165a1dcd80c7c545eb65b903",
        "https://raw.githubusercontent.com/pbatard/libwdi/v1.5.1/COPYING",
    ),
}
ZADIG_README = "zadig/SOURCES.md"


def zadig_notice():
    """The sources record shipped beside Zadig, from the current pins."""
    return (f"""# Zadig 2.9 (libwdi v1.5.1) by Pete Batard / Akeo Consulting

Variax Workbench uses Zadig to install the WinUSB driver for the PODxt Live
and the Variax USB Interface. Zadig is free software under the GNU General
Public License version 3 (COPYING.txt). It is included unchanged, with the
author's signature.

- Version: Zadig 2.9, libwdi release v1.5.1
- Complete source code for this version: {ZADIG_SOURCE}
""" + "".join(
        f"- {name.removeprefix('zadig/')}: {url}, SHA-256 {digest}\n"
        for name, (digest, url) in ZADIG_FILES.items()
    )).encode("ascii")


CONTENTS = (*APPS, "How to open.txt", "BUILD.txt", *ZADIG_FILES, ZADIG_README)
CHECKSUMS = "SHA256SUMS.txt"
GNU_TARGET = "x86_64-pc-windows-gnu"
GNU_BUILD_ORIGIN = "Linux MinGW-w64 cross-build"
GNU_VERIFICATION = "Static PE, imports and archive checks; native Windows smoke pending"


def compiler_commit(version):
    commits = re.findall(r"^commit-hash: ([0-9a-f]{40})$", version, re.M)
    if len(commits) != 1:
        raise ValueError("Expected one full Rust compiler commit hash")
    return commits[0]

# Imports supplied by Windows on the supported x64 systems. A new import needs
# review before it becomes part of the package's runtime requirements.
SYSTEM_DLLS = {
    "advapi32.dll", "bcrypt.dll", "bcryptprimitives.dll", "cfgmgr32.dll",
    "combase.dll", "comctl32.dll", "comdlg32.dll", "d3d11.dll", "d3d12.dll", "dbghelp.dll", "dcomp.dll",
    "dwmapi.dll", "dxgi.dll", "gdi32.dll", "imm32.dll", "kernel32.dll",
    "msimg32.dll", "msvcrt.dll", "ntdll.dll", "ole32.dll", "oleaut32.dll",
    "opengl32.dll", "powrprof.dll", "propsys.dll", "psapi.dll", "rpcrt4.dll",
    "secur32.dll", "setupapi.dll", "shell32.dll", "shlwapi.dll",
    "ucrtbase.dll", "user32.dll", "userenv.dll", "uxtheme.dll", "version.dll",
    "windowscodecs.dll", "winmm.dll", "winspool.drv", "ws2_32.dll", "wtsapi32.dll",
}


def windows_imports(data):
    def read(fmt, offset):
        if not 0 <= offset <= len(data) - struct.calcsize(fmt):
            raise ValueError("truncated PE executable")
        return struct.unpack_from(fmt, data, offset)

    if data[:2] != b"MZ":
        raise ValueError("missing DOS header")
    pe, = read("<I", 0x3C)
    if data[pe:pe + 4] != b"PE\0\0":
        raise ValueError("missing PE header")
    machine, count, _, _, _, header_size, flags = read("<HHIIIHH", pe + 4)
    optional = pe + 24
    magic, = read("<H", optional)
    if machine != 0x8664 or magic != 0x20B or not flags & 0x0002 or flags & 0x2000:
        raise ValueError("expected an x64 Windows executable")
    directories, = read("<I", optional + 108)
    if header_size < 112 or directories > (header_size - 112) // 8:
        raise ValueError("invalid PE data directories")

    def directory(index):
        return read("<II", optional + 112 + index * 8) if index < directories else (0, 0)

    if directory(4) != (0, 0):
        raise ValueError("expected an unsigned Windows executable")

    section_table = optional + header_size
    sections = [
        read("<IIII", section_table + 40 * index + 8)
        for index in range(count)
    ]

    def offset_of(rva, length):
        for _, address, raw_size, raw_offset in sections:
            delta = rva - address
            if 0 <= delta <= raw_size - length and raw_offset + delta + length <= len(data):
                return raw_offset + delta
        raise ValueError("PE import points outside the file")

    def dll_name(rva):
        offset = offset_of(rva, 1)
        end = data.find(b"\0", offset, offset + 256)
        if end < 0:
            raise ValueError("invalid PE import name")
        offset_of(rva, end - offset + 1)
        return data[offset:end].decode("ascii").lower()

    dlls = set()
    # Normal and delay-load import descriptors have distinct layouts.
    for index, width, name_field in ((1, 5, 3), (13, 8, 1)):
        address, size = directory(index)
        if (address, size) == (0, 0):
            continue
        stride = width * 4
        for delta in range(0, size - stride + 1, stride):
            fields = read("<" + "I" * width, offset_of(address + delta, stride))
            if not any(fields):
                break
            if index == 13 and fields[0] != 1:
                raise ValueError("unsupported PE delay-load address format")
            dlls.add(dll_name(fields[name_field]))
        else:
            raise ValueError("unterminated PE import table")

    if not dlls:
        raise ValueError("Windows executable has no imports")
    for dll in sorted(dlls):
        system_api = dll.startswith(("api-ms-win-", "ext-ms-win-")) and dll.endswith(".dll")
        if dll not in SYSTEM_DLLS and not system_api:
            raise ValueError(f"non-system DLL import: {dll}")
    return sorted(dlls)


def sha256(data):
    return hashlib.sha256(data).hexdigest()


def check_zadig(name, data):
    if sha256(data) != ZADIG_FILES[name][0]:
        raise ValueError(f"{name} does not match its pinned upstream release")
    return data


def fetch_zadig(cache=None):
    """Return the pinned Zadig files, downloading each once into the cache."""
    cache = Path(cache or os.environ.get("VARIAX_ZADIG_CACHE") or
                 Path(__file__).resolve().parents[2] / "target/shared-builds/zadig")
    cache.mkdir(parents=True, exist_ok=True)
    files = {}
    for name, (_, url) in ZADIG_FILES.items():
        path = cache / Path(name).name
        if not path.exists():
            partial = path.with_name(path.name + ".partial")
            with urllib.request.urlopen(url, timeout=60) as response:
                partial.write_bytes(check_zadig(name, response.read()))
            partial.replace(path)
        files[name] = check_zadig(name, path.read_bytes())
    return files


def checksum(data, name):
    return f"{sha256(data)}  {name}\n"


def build_zip(archive, binaries, instructions, build_info, zadig=None):
    zadig = fetch_zadig() if zadig is None else zadig
    payload = {
        title: (binaries / executable).read_bytes()
        for title, executable in APPS.items()
    }
    verification = [build_info.rstrip(), ""]
    for title, data in payload.items():
        verification.extend([
            f"{title}: {len(data)} bytes",
            "Windows system imports: " + ", ".join(windows_imports(data)),
        ])
    payload["How to open.txt"] = instructions.read_bytes()
    payload["BUILD.txt"] = ("\n".join(verification) + "\n").encode()
    for name in ZADIG_FILES:
        payload[name] = check_zadig(name, zadig[name])
    payload[ZADIG_README] = zadig_notice()
    payload[CHECKSUMS] = "".join(
        checksum(data, name) for name, data in payload.items()
    ).encode("ascii")
    with ZipFile(archive, "x", compression=ZIP_DEFLATED, compresslevel=9) as bundle:
        for name, data in payload.items():
            bundle.writestr(name, data)
    return verify_zip(archive, archive.with_suffix(".zip.sha256"), write_checksum=True)


def verify_zip(archive, detached_checksum, *, write_checksum=False):
    with ZipFile(archive) as bundle:
        if bundle.namelist() != [*CONTENTS, CHECKSUMS] or bundle.testzip() is not None:
            raise ValueError("unexpected or damaged ZIP contents")
        expected = "".join(checksum(bundle.read(name), name) for name in CONTENTS)
        if bundle.read(CHECKSUMS) != expected.encode("ascii"):
            raise ValueError("invalid checksums inside ZIP")
        for name in APPS:
            windows_imports(bundle.read(name))
        for name in ZADIG_FILES:
            check_zadig(name, bundle.read(name))
        if bundle.read(ZADIG_README) != zadig_notice():
            raise ValueError("unexpected Zadig notice")
        build_info = bundle.read("BUILD.txt").decode()
    detached = checksum(archive.read_bytes(), archive.name)
    if write_checksum:
        with detached_checksum.open("x", encoding="ascii", newline="\n") as output:
            output.write(detached)
    elif detached_checksum.read_text(encoding="ascii") != detached:
        raise ValueError("invalid ZIP checksum")
    return f"{build_info}\nZip: {archive.stat().st_size} bytes\nSHA-256: {detached}"
