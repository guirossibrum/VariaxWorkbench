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


def inventory(archive, decoder):
    routing = dispatch(archive)
    calls = []
    for start, blob in contiguous(memory_images(archive)[0]):
        for line in decode(decoder, start, blob).splitlines():
            match = DIRECT_CALL.fullmatch(line)
            if match is not None:
                calls.append(tuple(int(value, 16) for value in match.groups()))

    handlers = {}
    for opcode, route in routing["cases"].items():
        entry = int(route["handler"][2:], 16)
        stop = int(route["else"][2:], 16)
        # The comparison chain is also the lexical boundary of each case.
        # A tail branch or a call into another range is not scanned transitively.
        handlers[opcode] = [
            {"call_site": p(site), "target": p(target)}
            for site, target in calls if entry <= site < stop
        ]
    if sum(bool(items) for items in handlers.values()) < 30:
        raise ValueError("decoder output did not match the expected call-site profile")
    return {
        "archive_sha256": routing["archive_sha256"],
        "scope": "Lexical direct calls within each top-level handler; not transitive reachability",
        "cases": handlers,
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
