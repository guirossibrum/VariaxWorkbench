#!/usr/bin/env python3
"""Re-read pinned GearBox 3.72 and POD X3 driver immediates.

Static byte checks only. This does not execute vendor code, open a device,
or print a tone payload. Images live under the main checkout's ignored
analysis/ tree. Exit 0 when every pinned immediate matches.
"""

from __future__ import annotations

import hashlib
import struct
import sys
from pathlib import Path

GEARBOX_WIN_SHA256 = (
    "e643d4c497dd7030b55649b644550a4394ff78440bc06cef4513e3731f297d7d"
)
GEARBOX_MAC_SHA256 = (
    "40c6aee3d6e17cc7c40febabada2a411182d1cb3542f69f7d626bb33dd04178e"
)
PODX3LV_SHA256 = (
    "7a08e3476565e5ce8e7d8dd194f6ceb5a592a1d1503b03b1747c25efe1dbb251"
)
PODX3LV64_SHA256 = (
    "4e0b36ab8e8d0132705477e2ef38de4bf68e265c674cc5d15cc479d43ccfdfb4"
)
LINE6AUDIO_SHA256 = (
    "b7d58353a1411514ef2a84e71c6ab7a1277c315c4e21419d8f3b6baa95113a0b"
)

WIN_EXE = (
    "analysis/extracted/applications/gearbox-3.72/Windows/"
    "gearbox-3.72-win/GearBox/GearBox.exe"
)
MAC_EXE = (
    "analysis/extracted/applications/gearbox-3.72/macOS/gearbox-3.72-mac/"
    "GearBox/GearBox.mpkg/Contents/Packages/GearBox.pkg/Contents/payload/"
    "GearBox.app/Contents/MacOS/GearBox"
)
WIN_SYS = (
    "analysis/extracted/drivers/Line 6/Windows/pod-drivers-windows/"
    "Tools/Driver Archive/POD X3/L6PODX3LV.sys"
)
WIN64_SYS = (
    "analysis/extracted/drivers/Line 6/Windows/pod-drivers-windows/"
    "Tools/Driver Archive/POD X3/L6PODX3LV64.sys"
)
MAC_KEXT = (
    "analysis/extracted/applications/gearbox-3.72/macOS/gearbox-3.72-mac/"
    "GearBox/GearBox.mpkg/Contents/Packages/Line 6 Audio Driver.pkg/"
    "Contents/payload/Line6Audio.kext/Contents/MacOS/Line6Audio"
)


def analysis_root() -> Path:
    here = Path(__file__).resolve().parents[1]
    if (here / "analysis/extracted").is_dir():
        return here
    git = here / ".git"
    if git.is_file():
        line = git.read_text(encoding="utf-8").strip()
        if line.startswith("gitdir:"):
            gitdir = Path(line.split(":", 1)[1].strip())
            if not gitdir.is_absolute():
                gitdir = (here / gitdir).resolve()
            main = gitdir.parents[2]
            if (main / "analysis/extracted").is_dir():
                return main
    raise SystemExit("analysis/extracted is not present beside this checkout")


def sha256(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def pe_image_base_and_sections(data: bytes):
    pe = struct.unpack_from("<I", data, 0x3C)[0]
    if data[pe : pe + 4] != b"PE\0\0":
        raise ValueError("not a PE")
    coff = pe + 4
    section_count = struct.unpack_from("<H", data, coff + 2)[0]
    optional_size = struct.unpack_from("<H", data, coff + 16)[0]
    magic = struct.unpack_from("<H", data, coff + 20)[0]
    if magic == 0x10B:
        image_base = struct.unpack_from("<I", data, coff + 20 + 28)[0]
    elif magic == 0x20B:
        image_base = struct.unpack_from("<Q", data, coff + 20 + 24)[0]
    else:
        raise ValueError(f"unknown PE magic {magic:#x}")
    section_off = coff + 20 + optional_size
    sections = []
    for index in range(section_count):
        off = section_off + index * 40
        virtual_size, virtual_addr, raw_size, raw_ptr = struct.unpack_from(
            "<IIII", data, off + 8
        )
        sections.append((virtual_addr, virtual_size, raw_ptr, raw_size))
    return image_base, sections


def va_to_offset(data: bytes, va: int) -> int:
    image_base, sections = pe_image_base_and_sections(data)
    rva = va - image_base
    for virtual_addr, virtual_size, raw_ptr, raw_size in sections:
        span = max(virtual_size, raw_size)
        if virtual_addr <= rva < virtual_addr + span:
            return raw_ptr + (rva - virtual_addr)
    raise ValueError(f"VA {va:#x} is not in a section")


def expect(label: str, got: bytes, want: bytes, failures: list[str]) -> None:
    if got != want:
        failures.append(f"{label}: {got.hex()} != {want.hex()}")
    else:
        print(f"pass {label}")


def i386_slice(fat: bytes) -> bytes:
    magic, count = struct.unpack(">II", fat[:8])
    if magic != 0xCAFEBABE:
        raise ValueError("Line6Audio is not a fat Mach-O")
    cursor = 8
    for _ in range(count):
        cpu, _subtype, offset, size, _align = struct.unpack(
            ">IIIII", fat[cursor : cursor + 20]
        )
        cursor += 20
        if cpu == 7:
            return fat[offset : offset + size]
    raise ValueError("Line6Audio has no i386 slice")


def main() -> int:
    root = analysis_root()
    failures: list[str] = []
    windows = (root / WIN_EXE).read_bytes()
    macos = (root / MAC_EXE).read_bytes()
    driver = (root / WIN_SYS).read_bytes()
    driver64 = (root / WIN64_SYS).read_bytes()
    kext = (root / MAC_KEXT).read_bytes()
    for label, blob, pinned in (
        ("GearBox.exe", windows, GEARBOX_WIN_SHA256),
        ("GearBox mach-o", macos, GEARBOX_MAC_SHA256),
        ("L6PODX3LV.sys", driver, PODX3LV_SHA256),
        ("L6PODX3LV64.sys", driver64, PODX3LV64_SHA256),
        ("Line6Audio", kext, LINE6AUDIO_SHA256),
    ):
        digest = sha256(blob)
        if digest != pinned:
            failures.append(f"{label} SHA-256 {digest}")
        else:
            print(f"pass {label} SHA-256")

    windows_sites = {
        "disconnect pushes 5000": (0x4BC26B, bytes.fromhex("6888130000")),
        "connect pushes channel 3": (0x4BC408, bytes.fromhex("6a03")),
        "disconnect pushes command 6": (0x4BC241, bytes.fromhex("6a06")),
        "command 1 push": (0x4BB393, bytes.fromhex("6a01")),
        "command 2 push": (0x4BB365, bytes.fromhex("6a02")),
        "property constructor stores the counter at +12": (
            0x4A9F9E,
            bytes.fromhex("88460c"),
        ),
        "property counter image byte is 1": (0x640734, bytes.fromhex("01000000")),
        "CRT init constructs the session": (0x5A2BA0, bytes.fromhex("b9287e6a00")),
    }
    for label, (va, want) in windows_sites.items():
        off = va_to_offset(windows, va)
        expect(label, windows[off : off + len(want)], want, failures)

    driver_sites = {
        "short record stores 1 at byte 2": (0x7693A, bytes.fromhex("c6410201")),
        "chunk length 0x40": (0x6F9DC, bytes.fromhex("c745f840000000")),
        "remainder mask 0x3f": (0x6F9E8, bytes.fromhex("83e03f")),
        "URB function 9": (0x79389, bytes.fromhex("6a09")),
        "URB size 0x48": (0x79390, bytes.fromhex("6a48")),
    }
    for label, (va, want) in driver_sites.items():
        off = va_to_offset(driver, va)
        expect(label, driver[off : off + len(want)], want, failures)

    driver64_sites = {
        "64-bit short record stores 1 at byte 2": (0x8FB98, bytes.fromhex("c6420201")),
        "64-bit payload starts at offset 4": (0x8FB9C, bytes.fromhex("488d4a04")),
        "64-bit class 0x90000 calls slot 0x100": (
            0x2B90F,
            bytes.fromhex("ff9000010000"),
        ),
        "64-bit chunk length 0x40": (0x88DFB, bytes.fromhex("bf40000000")),
        "64-bit URB function 9": (0x9507C, bytes.fromhex("b809000000")),
        "64-bit URB size 0x80": (0x95086, bytes.fromhex("b880000000")),
        "64-bit descriptor type byte is 5": (0x9408B, bytes.fromhex("80790105")),
    }
    for label, (va, want) in driver64_sites.items():
        off = va_to_offset(driver64, va)
        expect(label, driver64[off : off + len(want)], want, failures)

    slice_bytes = i386_slice(kext)
    # Ghidra VA 0x36213 plus the MH_OBJECT file delta 0x320.
    expect(
        "mac short record stores 1 at byte 2",
        slice_bytes[0x36533:0x36537],
        bytes.fromhex("c6460201"),
        failures,
    )
    gearbox_i386 = i386_slice(macos)
    expect(
        "mac property constructor stores the counter at +12",
        gearbox_i386[0x18F8A8:0x18F8AB],
        bytes.fromhex("88430c"),
        failures,
    )
    expect(
        "mac property counter image byte is 1",
        gearbox_i386[0x2E3C00:0x2E3C04],
        bytes.fromhex("01000000"),
        failures,
    )
    mac_class_immediates = {
        "mac send class 0x90000": (0x18FCCE, "c744240400000900"),
        "mac send class 0x4000e": (0x1837DD, "c74424040e000400"),
        "mac class-read 0x40001": (0x3CE6A, "c744240401000400"),
        "mac class-read 0x30004": (0x3CEE0, "c744240404000300"),
        "mac class-read 0x4000f": (0x184745, "c74424040f000400"),
        "mac class-read 0x10007": (0x18676E, "c744240407000100"),
    }
    for label, (off, hexbytes) in mac_class_immediates.items():
        want = bytes.fromhex(hexbytes)
        expect(label, gearbox_i386[off : off + len(want)], want, failures)
    for label, blob, dword in (
        ("windows 0x400a0004", windows, 0x400A0004),
        ("windows 0x20000300", windows, 0x20000300),
        ("mac 0x400a0004", macos, 0x400A0004),
        ("mac 0x20000300", macos, 0x20000300),
    ):
        count = blob.count(struct.pack("<I", dword))
        if count < 1:
            failures.append(f"{label} count {count}")
        else:
            print(f"pass {label} count {count}")

    if failures:
        print("FAIL")
        for item in failures:
            print(item)
        return 1
    print("PASS")
    return 0


if __name__ == "__main__":
    sys.exit(main())
