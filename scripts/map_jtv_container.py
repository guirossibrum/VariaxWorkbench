"""Index the private Tyler Variax 2.23 archive without exporting image bytes."""

import argparse
from collections import Counter
import hashlib
import json
from pathlib import Path
import struct

from map_firmware import loader_records

ARCHIVE_SHA256 = "2fef487fa9e16ff0db123d8c7a53ffc8bfdcdf0cf7e100d20f91f305f10f01cf"


def parse(archive):
    if hashlib.sha256(archive).hexdigest() != ARCHIVE_SHA256:
        raise ValueError("expected the exact archived Tyler Variax 2.23 container")
    if struct.unpack_from(">4sI4s", archive) != (b"FORM", len(archive) - 8, b"L6FF"):
        raise ValueError("invalid FORM/L6FF envelope")

    cursor = 12
    head = data = None
    regions = []
    chunks = []
    while cursor < len(archive):
        tag, size = struct.unpack_from(">4sI", archive, cursor)
        end = cursor + 8 + size
        if end + size % 2 > len(archive):
            raise ValueError("chunk extends past the FORM boundary")
        payload = archive[cursor + 8:end]
        chunks.append({"tag": tag.decode("ascii"), "offset": cursor, "bytes": size})
        if tag == b"HEAD" and len(payload) == 52 and head is None:
            head = payload
        elif tag == b"dinf" and len(payload) == 16:
            regions.append(struct.unpack(">4I", payload))
        elif tag == b"data" and data is None:
            data = payload
        else:
            raise ValueError("unexpected chunk tag, size, or repetition")
        cursor = end + size % 2

    if head is None or data is None or not regions:
        raise ValueError("missing required chunks")
    fmt, version, product, compression, image_length = struct.unpack_from(">5I", head)
    if (fmt, version, product, compression, image_length) != (0x10000, 0x2230000, 0x70005, 0, 0):
        raise ValueError("unexpected HEAD declaration")
    if any(head[20:]):
        raise ValueError("expected empty MD5 and reserved fields in this profile")

    next_offset = 0
    for _, region_version, offset, size in regions:
        if region_version != version or offset != next_offset or not size:
            raise ValueError("invalid region version or coverage")
        next_offset += size
    if next_offset != len(data):
        raise ValueError("regions do not exactly cover the data chunk")
    return chunks, regions, data


def type_2_code(data, regions):
    _, _, offset, size = next(region for region in regions if region[0] == 2)
    if size < 0x1000:
        raise ValueError("type-2 code sector is truncated")
    sector = data[offset:offset + 0x1000]
    count = int.from_bytes(sector[0xFFE:0x1000], "little")
    checksum = int.from_bytes(sector[0xFFB:0xFFE], "little")
    end = count * 3
    if not 0 < end <= 0xFFB:
        raise ValueError("type-2 code count overlaps the trailer")
    code = sector[:end]
    computed = sum(int.from_bytes(code[i:i + 3], "little")
                   for i in range(0, end, 3)) & 0xFFFFFF
    if computed != checksum:
        raise ValueError("type-2 code checksum mismatch")
    return code, checksum


def inventory(archive):
    chunks, regions, data = parse(archive)
    boot = data[:regions[0][3]]
    loads = loader_records(boot, exact=False)
    end = loads["consumed_bytes"]
    checksum = int.from_bytes(boot[end:end + 3], "little")
    checksum_computed = sum(
        int.from_bytes(boot[offset:offset + 3], "little")
        for offset in range(0, end, 3)
    ) & 0xFFFFFF
    if checksum != checksum_computed:
        raise ValueError("type-0 loader checksum mismatch")
    padding = boot[end + 3:]
    if padding != b"\xff" * len(padding) or not loads["entry_covered_by_tag_zero"]:
        raise ValueError("unexpected loader padding or entry")
    stage, stage_checksum = type_2_code(data, regions)
    counts = Counter(r["memory_tag_raw"] for r in loads["records"])
    return {
        "source": "Tyler Variax 2.23",
        "archive_bytes": len(archive),
        "archive_sha256": ARCHIVE_SHA256,
        "chunks": chunks,
        "format_version": "0x00010000",
        "version_word": "0x02230000",
        "product_id": "0x00070005",
        "compression_code": 0,
        "head_image_length": 0,
        "head_md5_present": False,
        "head_reserved_all_zero": True,
        "data_bytes": len(data),
        "data_sha256": hashlib.sha256(data).hexdigest(),
        "regions": [
            {"type_raw": tag, "offset_in_data": offset, "bytes": size,
             "sha256": hashlib.sha256(data[offset:offset + size]).hexdigest()}
            for tag, _, offset, size in regions
        ],
        "type_2_code": {
            "candidate_program_base": "P:0x0300",
            "word_count_offset": 0xFFE,
            "checksum_offset": 0xFFB,
            "program_bytes": len(stage),
            "checksum_u24": stage_checksum,
            "checksum_matches": True,
        },
        "type_0_loader": {
            "record_counts_by_tag": {str(tag): count for tag, count in sorted(counts.items())},
            "checksum_offset": end,
            "checksum_u24": checksum,
            "checksum_matches": True,
            "padding_ff_bytes": len(padding),
            **loads,
        },
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("archive", type=Path)
    parser.add_argument("--check", type=Path)
    args = parser.parse_args()
    try:
        if not args.archive.is_file():
            raise ValueError("archive must be a regular file")
        result = inventory(args.archive.read_bytes())
        if args.check is None:
            print(json.dumps(result, indent=2))
        elif result != json.loads(args.check.read_text()):
            raise ValueError(f"inventory differs from {args.check}")
        else:
            print("PASS: container and load-record inventory")
    except (OSError, ValueError, struct.error) as error:
        parser.exit(1, f"{parser.prog}: {error}\n")


if __name__ == "__main__":
    main()
