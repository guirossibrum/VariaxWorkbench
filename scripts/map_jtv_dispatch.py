"""Rebuild the Tyler Variax 2.23 MIDI/SysEx dispatch index from load records."""

import argparse
import json
from pathlib import Path

from map_firmware import loader_records
from map_jtv_container import ARCHIVE_SHA256, parse

SYSEX = 0x31B2
FIRST_COMPARE = 0x3230
EXIT = 0x378B


def memory_images(archive):
    _, regions, data = parse(archive)
    raw = data[:regions[0][3]]
    spaces = {0: {}, 1: {}, 2: {}}
    for record in loader_records(raw, exact=False)["records"]:
        offset = record["header_byte_offset"] + 9
        address = record["destination_word_raw"]
        words = spaces[record["memory_tag_raw"]]
        for index in range(record["word_count"]):
            start = offset + index * 3
            words[address + index] = int.from_bytes(raw[start:start + 3], "little")
    return spaces


def p(address):
    return f"P:0x{address:04X}"


def compare(program, address):
    word = program[address]
    if word == 0x0140C5:
        return program[address + 1], address + 2
    if word & ~0x3F00 == 0x014085:
        return (word >> 8) & 0x3F, address + 1
    raise ValueError(f"expected immediate comparison on A at {p(address)}")


def next_case(program, address):
    word = program[address]
    if word == 0x0AF0AA and program[address + 1] == EXIT:
        return EXIT, address + 2
    if word & ~0x3DF == 0x052400:
        offset = ((word & 0x3C0) >> 1) | (word & 0x1F)
        if offset & 0x100:
            offset -= 0x200
        return address + 1, address + offset
    raise ValueError(f"expected dispatch branch at {p(address)}")


def pointer_table(program, address, size):
    targets = [program[address + index] for index in range(size)]
    if any(target not in program or address <= target < address + size for target in targets):
        raise ValueError(f"invalid pointer table at {p(address)}")
    return {str(i): p(target) for i, target in enumerate(targets)}


def inventory(archive):
    program, _, _ = memory_images(archive).values()
    cases = {}
    cursor = FIRST_COMPARE
    while cursor != EXIT:
        opcode, branch = compare(program, cursor)
        handler, following = next_case(program, branch)
        if following <= cursor or following > EXIT or not 0 <= opcode <= 0x7F:
            raise ValueError(f"invalid comparison chain at {p(cursor)}")
        key = f"0x{opcode:02X}"
        if key in cases:
            raise ValueError(f"duplicate opcode {key}")
        cases[key] = {"compare": p(cursor), "handler": p(handler), "else": p(following)}
        cursor = following

    return {
        "archive_sha256": ARCHIVE_SHA256,
        "receive_paths": {
            "program_change": p(0x3105),
            "control_change": p(0x310A),
            "sysex": p(SYSEX),
            "universal_identity": p(0x31B9),
            "line_6_family_compare": p(0x31FC),
            "line_6_family_07_member_filter": p(0x3223),
            "line_6_non_07_conditional_relay": p(0x31FE),
        },
        "entry_count": len(cases),
        "default_return": p(EXIT),
        "cases": cases,
        "selector_tables": {
            "0x52": {"base": p(0x347C), "targets": pointer_table(program, 0x347C, 6)},
            "0x75": {"base": p(0x3643), "targets": pointer_table(program, 0x3643, 8)},
        },
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("archive", type=Path)
    parser.add_argument("--check", type=Path)
    args = parser.parse_args()
    try:
        result = inventory(args.archive.read_bytes())
        if args.check is None:
            print(json.dumps(result, indent=2))
        elif json.loads(args.check.read_text()) != result:
            raise ValueError(f"inventory differs from {args.check}")
        else:
            print(f"PASS: {result['entry_count']} SysEx cases and two selector tables")
    except (KeyError, OSError, ValueError) as error:
        parser.exit(1, f"{parser.prog}: {error}\n")


if __name__ == "__main__":
    main()
