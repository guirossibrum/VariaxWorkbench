#!/usr/bin/env python3
"""Write a local P/X/Y image of Tyler Variax 2.23 for the handler emulator.

The file is the load image. Do not commit it. Usage:
  python3 scripts/export_jtv_handler_image.py ARCHIVE [IMAGE]

IMAGE defaults to the main checkout's ignored
analysis/jtv-506/jtv-223-image.bin. A linked worktree still resolves
that directory from git's common dir.
"""

import struct
import subprocess
import sys
from pathlib import Path

from map_jtv_container import ARCHIVE_SHA256
from map_jtv_dispatch import memory_images


def main_checkout():
    raw = subprocess.check_output(
        ["git", "rev-parse", "--git-common-dir"], text=True
    ).strip()
    common = Path(raw)
    if not common.is_absolute():
        common = Path.cwd() / common
    common = common.resolve()
    if common.name != ".git":
        raise SystemExit("git common dir is not a .git directory")
    return common.parent


def default_image():
    return main_checkout() / "analysis" / "jtv-506" / "jtv-223-image.bin"


def main():
    if len(sys.argv) not in (2, 3):
        raise SystemExit(
            "usage: export_jtv_handler_image.py ARCHIVE [IMAGE]\n"
            "IMAGE defaults to <main checkout>/analysis/jtv-506/jtv-223-image.bin"
        )
    archive_path = Path(sys.argv[1])
    image_path = Path(sys.argv[2]) if len(sys.argv) == 3 else default_image()
    image_path = image_path.resolve()
    allowed = (main_checkout() / "analysis").resolve()
    if "research" in image_path.parts or not image_path.is_relative_to(allowed):
        raise SystemExit(
            "refusing to write the load image outside the main checkout's analysis/"
        )
    image_path.parent.mkdir(parents=True, exist_ok=True)
    archive = archive_path.read_bytes()
    spaces = memory_images(archive)
    # Tag 0 is P, tag 1 is X, tag 2 is Y. Y:1117 in this archive is 0x4D3.
    if spaces[2].get(0x1117) != 0x4D3 or spaces[2].get(0x1109) != 0x05:
        raise SystemExit("Y image does not have the expected identity words")
    blob = bytearray(b"JTV1")
    blob += bytes.fromhex(ARCHIVE_SHA256)
    for tag in (0, 1, 2):
        words = spaces[tag]
        blob += struct.pack("<I", len(words))
        for address, word in sorted(words.items()):
            blob += struct.pack("<II", address, word & 0xFFFFFF)
    image_path.write_bytes(blob)
    print(f"wrote {image_path} ({len(blob)} bytes)")


if __name__ == "__main__":
    main()
