"""Decode Tyler Variax 2.23 program ranges into a new, private directory."""

import argparse
from pathlib import Path
import subprocess

from map_jtv_container import parse
from map_jtv_dispatch import memory_images


def contiguous(program):
    blocks = []
    for address, value in sorted(program.items()):
        if not blocks or address != blocks[-1][0] + len(blocks[-1][1]) // 3:
            blocks.append((address, bytearray()))
        blocks[-1][1].extend(value.to_bytes(3, "little"))
    return blocks


def decode(decoder, start, blob):
    return subprocess.check_output(
        [str(decoder.resolve()), "-f", "u24le", "--start", hex(start), "--color", "never"],
        input=blob,
    ).decode("utf-8")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("archive", type=Path)
    parser.add_argument("--decoder", type=Path, required=True)
    parser.add_argument("--private-output", type=Path, required=True)
    args = parser.parse_args()
    try:
        archive = args.archive.read_bytes()
        _, regions, data = parse(archive)
        program = memory_images(archive)[0]
        _, _, offset, _ = next(region for region in regions if region[0] == 2)
        # The candidate base makes the initial absolute DO endpoints and
        # calls land on the corresponding local instructions.
        boot_overlay = data[offset:offset + 0xE61]
        decoded = {
            "type-0-loaded-program.dis.txt": "".join(
                f"\nSEGMENT P:{start:X}..{start + len(blob) // 3:X}\n"
                + decode(args.decoder, start, blob)
                for start, blob in contiguous(program)
            ),
            "type-2-candidate-program-P0300.dis.txt": decode(args.decoder, 0x300, boot_overlay),
        }
        args.private_output.mkdir(parents=True, exist_ok=True)
        for name in decoded:
            if (args.private_output / name).exists():
                raise FileExistsError(args.private_output / name)
        for name, content in decoded.items():
            with (args.private_output / name).open("x") as stream:
                stream.write(content)
    except (OSError, ValueError, subprocess.CalledProcessError) as error:
        parser.exit(1, f"{parser.prog}: {error}\n")


if __name__ == "__main__":
    main()
