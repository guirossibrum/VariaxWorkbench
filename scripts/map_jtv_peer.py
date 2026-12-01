"""Verify the transfer counts and memory ranges of the 2.23 peer DSP."""

import argparse
import json
from pathlib import Path
import re
import subprocess

from map_jtv_container import ARCHIVE_SHA256, parse, type_2_code
from map_jtv_disassembly import contiguous, decode
from map_jtv_dispatch import memory_images, p

LINE = re.compile(r"^P:\$([0-9A-F]{6}) +(?:[0-9A-F]{6} +){1,2}(.+)$")


def instructions(source):
    result = {}
    for line in source.splitlines():
        match = LINE.fullmatch(line)
        if match:
            result[int(match[1], 16)] = match[2].strip()
    return result


def operand(program, address, pattern):
    match = re.fullmatch(pattern, program[address])
    if not match:
        raise ValueError(f"unexpected decoded instruction at {p(address)}")
    return int(match[1], 16)


def inventory(archive, decoder):
    _, regions, data = parse(archive)
    stage, _ = type_2_code(data, regions)
    peer = instructions(decode(decoder, 0x300, stage))
    main = {}
    for address, words in contiguous(memory_images(archive)[0]):
        main.update(instructions(decode(decoder, address, words)))

    transfer_groups = operand(main, 0x520E, r"do #\$([0-9a-f]+),\$523a")
    words_per_group = operand(main, 0x5215, r"move #>\$([0-9a-f]+),a")
    pair_count = operand(peer, 0x78D, r"do #\$([0-9a-f]+),\$0795")
    if words_per_group != 2 * pair_count:
        raise ValueError("sender and receiver group widths disagree")
    for program, address, expected in (
        (main, 0x5212, "move #$037f80,r0"),
        (peer, 0x787, "move #$037f80,r0"),
        (peer, 0x791, "move a1,y:(r5)-"),
        (peer, 0x794, "move a1,y:(r6)+"),
        (peer, 0x368, "move a1,y:(r5)+"),
        (peer, 0x38C, "move y1,y:$ffffd0"),
    ):
        if program[address] != expected:
            raise ValueError(f"peer handoff instruction differs at {p(address)}")

    ranges = []
    stream_word = 2 * words_per_group
    for count_site, start_site, receive_site, mac_site in (
        (0x399, 0x39B, 0x39D, 0x638),
        (0x39E, 0x3A0, 0x3A2, 0x675),
        (0x3A3, 0x3A5, 0x3A7, 0x6B4),
    ):
        count = operand(peer, count_site, r"move #\$([0-9a-f]+),a")
        start = operand(peer, start_site, r"move #\$([0-9a-f]+),r5")
        macs_after_first = operand(peer, mac_site, r"do #\$([0-9a-f]+),\$[0-9a-f]+")
        if count != macs_after_first + 1 or count % words_per_group:
            raise ValueError(f"transfer and filter sizes disagree at {p(receive_site)}")
        ranges.append({
            "receive_call": p(receive_site),
            "stream_word_offset": stream_word,
            "group_count": count // words_per_group,
            "tap_count": count,
            "y_start": f"Y:0x{start:04X}",
            "y_end_inclusive": f"Y:0x{start + count - 1:04X}",
            "tap_order": "Even input words descend in the lower half. Odd input words ascend in the upper half.",
            "mac_loop": p(mac_site),
        })
        stream_word += count
    if stream_word != transfer_groups * words_per_group:
        raise ValueError("peer layout does not consume the sender's full count")

    return {
        "archive_sha256": ARCHIVE_SHA256,
        "main_transfer_groups": transfer_groups,
        "words_per_group": words_per_group,
        "first_group_destination": "Y:0x0010–0x001F",
        "second_group": "Consumed by the decode loop at P:0x0386 with no coefficient store",
        "coefficient_ranges": ranges,
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("archive", type=Path)
    parser.add_argument("--decoder", type=Path, required=True)
    parser.add_argument("--check", type=Path)
    args = parser.parse_args()
    try:
        result = inventory(args.archive.read_bytes(), args.decoder)
        if args.check is None:
            print(json.dumps(result, indent=2))
        elif json.loads(args.check.read_text()) != result:
            raise ValueError(f"inventory differs from {args.check}")
        else:
            print("PASS: three peer coefficient ranges and transfer counts")
    except (KeyError, OSError, ValueError, subprocess.CalledProcessError) as error:
        parser.exit(1, f"{parser.prog}: {error}\n")


if __name__ == "__main__":
    main()
