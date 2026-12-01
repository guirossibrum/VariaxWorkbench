"""Check Tyler Variax 2.23 program names and additive checksums in type 1."""

import argparse
from collections import defaultdict
import hashlib
import json
from pathlib import Path

from map_jtv_container import ARCHIVE_SHA256, parse
from map_jtv_dispatch import memory_images

SECTOR_BYTES = 0x1000
PROGRAM_BYTES = 0xCCC
NAME_OFFSET = 0x9F9
NAME_BYTES = 18


def name_of(program):
    raw = program[NAME_OFFSET:NAME_OFFSET + NAME_BYTES]
    text = b"".join(raw[i:i + 3][::-1] for i in range(0, len(raw), 3))
    if not all(0x20 <= character <= 0x7E for character in text):
        raise ValueError("program name is not printable ASCII")
    return text.decode("ascii").rstrip()


def checked_program(program, offset):
    payload = program[:-3]
    stored = int.from_bytes(program[-3:], "little")
    checksum = sum(int.from_bytes(payload[i:i + 3], "little")
                   for i in range(0, len(payload), 3)) & 0xFFFFFF
    if len(program) != PROGRAM_BYTES or checksum != stored:
        raise ValueError(f"program checksum or length mismatch at type-1 offset {offset:#x}")
    return {
        "offset_in_type_1": offset,
        "name": name_of(payload),
        "program_sha256": hashlib.sha256(program).hexdigest(),
    }


def bank_directories(archive):
    y = memory_images(archive)[2]
    directories = []
    for base in (0x1B1A, 0x1BC1):
        names = []
        for bank in range(22):
            address = base + bank * 6
            packed_name = b"".join(y[address + i].to_bytes(3, "big") for i in range(6))
            name, terminator, remainder = packed_name.partition(b"\0")
            if (not name or not terminator or any(c not in (0, 0x20) for c in remainder)
                    or not all(0x20 <= c <= 0x7E for c in name)):
                raise ValueError(f"unexpected bank name field at Y:{address:#x}")
            names.append(name.decode("ascii"))
        directories.append({"base": f"Y:0x{base:04X}", "names": names})
    return directories


def tuning_directories(archive):
    y = memory_images(archive)[2]
    directories = []
    for profile, base in enumerate((0x1A9C, 0x1AC6, 0x1AF0)):
        values = 0x19C4 + 72 * profile
        tunings = []
        for index in range(12):
            name = b"".join(y[base + index * 3 + i].to_bytes(3, "big") for i in range(3))
            if not all(0x20 <= c <= 0x7E for c in name):
                raise ValueError(f"unexpected tuning name at index {index}")
            offsets = []
            for string in range(6):
                word = y[values + index * 6 + string]
                signed = word if word < 0x800000 else word - 0x1000000
                numerator = signed * 12
                semitones = round(numerator / 0x800000)
                if abs(numerator - semitones * 0x800000) >= 12:
                    raise ValueError(f"nonintegral tuning offset at index {index}")
                offsets.append(semitones)
            tunings.append({"selector": index, "name": name.decode("ascii").rstrip(),
                            "semitones_treble_to_bass": offsets})
        directories.append({"name_base": f"Y:0x{base:04X}",
                            "offset_base": f"Y:0x{values:04X}", "tunings": tunings})
    return directories


def inventory(archive):
    _, regions, data = parse(archive)
    _, _, offset, size = next(region for region in regions if region[0] == 1)
    if size != 64 * SECTOR_BYTES:
        raise ValueError("unexpected type-1 region size")
    records = []
    acoustic_sectors = defaultdict(list)
    copies = defaultdict(list)
    for index in range(60):
        relative = index * SECTOR_BYTES
        sector = data[offset + relative:offset + relative + SECTOR_BYTES]
        program = sector[:PROGRAM_BYTES]
        record = checked_program(program, relative)
        if sector[PROGRAM_BYTES:] != b"\xff" * (SECTOR_BYTES - PROGRAM_BYTES):
            raise ValueError(f"unexpected padding in sector {index}")
        acoustic_marker = int.from_bytes(program[0x72F:0x732], "little")
        acoustic_selector = int.from_bytes(program[0x732:0x735], "little")
        if acoustic_marker == 0x100001:
            acoustic_sectors[acoustic_selector].append(index)
        copies[record["program_sha256"]].append(index)
        records.append({"sector": index, **record})

    tail_start = 60 * SECTOR_BYTES
    tail_programs = []
    for index in range(5):
        relative = tail_start + index * PROGRAM_BYTES
        program = data[offset + relative:offset + relative + PROGRAM_BYTES]
        tail_programs.append({"index": index, **checked_program(program, relative)})
    tail_padding = data[offset + tail_start + 5 * PROGRAM_BYTES:offset + size]
    if tail_padding != b"\xff" * 3 + b"\0":
        raise ValueError("unexpected padding after the packed type-1 programs")

    _, _, model_offset, model_size = next(region for region in regions if region[0] == 2)
    if model_size != 6 * 0x5000:
        raise ValueError("unexpected type-2 region size")
    tables = []
    for index in range(1, 6):
        start = model_offset + index * 0x5000
        block = data[start:start + 0x5000]
        used = len(block.rstrip(b"\xff"))
        identifier = int.from_bytes(block[:3], "big")
        if (used, identifier) != (0x4863, index):
            raise ValueError(f"unexpected type-2 block boundary or prefix at {index}")
        tables.append({
            "offset_in_type_2": index * 0x5000,
            "selector": index,
            "matching_acoustic_program_sectors": acoustic_sectors[index],
            "used_bytes": used,
            "words_after_prefix": (used - 3) // 3,
            "sha256": hashlib.sha256(block[:used]).hexdigest(),
        })
    checksummed_blocks = []
    for index in range(5):
        offset_in_type_2 = 0x1800 + index * 0x700
        start = model_offset + offset_in_type_2
        block = data[start:start + 0x700]
        checksum_offset = 0x6FC
        checksum = sum(
            int.from_bytes(block[i:i + 3], "big")
            for i in range(0, checksum_offset, 3)
        ) & 0xFFFFFF
        if checksum != int.from_bytes(block[checksum_offset:checksum_offset + 3], "big"):
            raise ValueError(f"type-2 sub-block checksum mismatch at {offset_in_type_2:#x}")
        if block[-1] != 0 or len(block[:checksum_offset].rstrip(b"\xff")) != 0x549:
            raise ValueError(f"unexpected type-2 sub-block extent at {offset_in_type_2:#x}")
        related_sector = index + 45
        start_in_type_1 = offset + related_sector * SECTOR_BYTES + 37 * 3
        span = 13 * 3
        reference = data[start_in_type_1:start_in_type_1 + span]
        expected = b"".join(reference[i:i + 3][::-1] for i in range(0, span, 3))
        if block[3:3 + span] != expected:
            raise ValueError(f"type-2 sub-block prefix mismatch against sector {related_sector}")
        checksummed_blocks.append({
            "offset_in_type_2": offset_in_type_2,
            "bytes": 0x700,
            "used_bytes_before_checksum": 0x549,
            "checksum_offset": checksum_offset,
            "checksum_matches": True,
            "matching_acoustic_program_sector": related_sector,
            "matching_words_at_program_word_37": 13,
            "sha256": hashlib.sha256(block).hexdigest(),
        })
    return {
        "archive_sha256": ARCHIVE_SHA256,
        "type_1_sector_bytes": SECTOR_BYTES,
        "type_1_sector_count": 64,
        "named_program_bytes": PROGRAM_BYTES,
        "checksum_offset": PROGRAM_BYTES - 3,
        "checked_programs": len(records) + len(tail_programs),
        "name_offset": NAME_OFFSET,
        "name_bytes": NAME_BYTES,
        "identical_program_sector_groups": [group for group in copies.values() if len(group) > 1],
        "named_programs": records,
        "packed_tail_programs": tail_programs,
        "bank_directories": bank_directories(archive),
        "tuning_directories": tuning_directories(archive),
        "type_2_checksum_blocks_in_first_block": checksummed_blocks,
        "type_2_candidate_table_blocks": tables,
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
        elif result != json.loads(args.check.read_text()):
            raise ValueError(f"inventory differs from {args.check}")
        else:
            print(f"PASS: {result['checked_programs']} program checksums and five type-2 blocks")
    except (KeyError, OSError, ValueError) as error:
        parser.exit(1, f"{parser.prog}: {error}\n")


if __name__ == "__main__":
    main()
