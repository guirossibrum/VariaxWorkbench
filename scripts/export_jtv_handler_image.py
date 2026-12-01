#!/usr/bin/env python3
"""Write a local P/X/Y image of Tyler Variax 2.23 for the handler emulator.

The file is the load image. Do not commit it. Usage:
  python3 scripts/export_jtv_handler_image.py ARCHIVE IMAGE
"""

import struct
import sys
from pathlib import Path

from map_jtv_container import ARCHIVE_SHA256
from map_jtv_dispatch import memory_images


def main():
    if len(sys.argv) != 3:
        raise SystemExit("usage: export_jtv_handler_image.py ARCHIVE IMAGE")
    archive_path = Path(sys.argv[1])
    image_path = Path(sys.argv[2])
    if image_path.is_relative_to(Path.cwd()) or "research" in image_path.parts:
        raise SystemExit("refusing to write the load image inside the worktree")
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
