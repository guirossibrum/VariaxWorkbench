"""Index direct call sites in the 2.23 comparison-chain handlers."""

import argparse
import json
from pathlib import Path
import re
import subprocess

from map_jtv_disassembly import contiguous, decode
from map_jtv_dispatch import inventory as dispatch, memory_images, p

DIRECT_CALL = re.compile(
    r"^P:\$([0-9A-F]+) +(?:[0-9A-F]{6} +){1,2}"
    r"(?:jsr|bsr) >?\$([0-9a-f]+)$"
)


TRACE_SECTIONS = {
    "spi_status_poll": (0x259E, 0x25B5),
    "spi_single_byte_program": (0x270B, 0x2731),
    "spi_sector_erase": (0x2793, 0x27AA),
    "settings_store": (0x27AA, 0x27B7),
    "bank_directory_store": (0x2810, 0x2822),
    "slot_store": (0x282A, 0x2842),
    "main_code_store": (0x28B5, 0x2913),
    "relay_update": (0x2F8C, 0x2FB5),
    "relay_publish": (0x2FB5, 0x2FF4),
    "word_code_load": (0x37D4, 0x380F),
    "session_notice": (0x380F, 0x3819),
    "session_control_change": (0x3819, 0x3830),
    "session_program_change": (0x3966, 0x3978),
    "post_load_restart": (0x3A3F, 0x3A60),
    "packed_main_code_load": (0x3A61, 0x3AB0),
    "packed_slot_load": (0x3AB0, 0x3AE9),
    "packed_peer_code_load": (0x3AE9, 0x3B0D),
    "packed_chunk_receive": (0x3B14, 0x3DF4),
    "pending_notice_dispatch": (0x4ACF, 0x4AF1),
}

NOTICE_TARGETS = (0x380F, 0x3819, 0x3966, 0x3A33)


def inventory(archive, decoder):
    routing = dispatch(archive)
    calls = []
    for start, blob in contiguous(memory_images(archive)[0]):
        for line in decode(decoder, start, blob).splitlines():
            match = DIRECT_CALL.fullmatch(line)
            if match is not None:
                calls.append(tuple(int(value, 16) for value in match.groups()))

    def call_index(entry, stop):
        return [{"call_site": p(site), "target": p(target)}
                for site, target in calls if entry <= site < stop]

    # Tail branches and code reached through calls are outside each
    # lexical range. The audit explains how those edges join the ranges.
    handlers = {
        opcode: call_index(int(route["handler"][2:], 16), int(route["else"][2:], 16))
        for opcode, route in routing["cases"].items()
    }
    if sum(bool(items) for items in handlers.values()) < 30:
        raise ValueError("decoder output did not match the expected call-site profile")
    return {
        "archive_sha256": routing["archive_sha256"],
        "scope": "Lexical direct calls within each top-level handler; not transitive reachability",
        "cases": handlers,
        "helper_sections": {
            label: {"start": p(start), "end_exclusive": p(end), "calls": call_index(start, end)}
            for label, (start, end) in TRACE_SECTIONS.items()
        },
        "direct_notice_helper_callers": {
            p(target): [p(site) for site, callee in calls if callee == target]
            for target in NOTICE_TARGETS
        },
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
            print(f"PASS: direct call sites in {len(result['cases'])} handler ranges")
    except (OSError, ValueError, subprocess.CalledProcessError) as error:
        parser.exit(1, f"{parser.prog}: {error}\n")


if __name__ == "__main__":
    main()
