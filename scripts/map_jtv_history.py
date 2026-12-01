"""Compare statically dispatched opcode values in Tyler 2.23 and Variax 3.10."""

import argparse
import json
from pathlib import Path

from map_jtv_dispatch import inventory as jtv_dispatch
from map_variax_dispatch import RETURN as VARIAX_RETURN


def inventory(archive, reference):
    current = jtv_dispatch(archive)
    old_targets = reference["targets"]
    old_active = {opcode for opcode, target in old_targets.items()
                  if int(target[2:], 16) != VARIAX_RETURN}
    new_targets = current["cases"]
    new_active = {opcode for opcode, case in new_targets.items()
                  if case["handler"] != current["default_return"]}
    return {
        "archive_sha256": current["archive_sha256"],
        "reference_archive_sha256": reference["archive_sha256"],
        "scope": "Dispatch presence only; same opcode is not evidence of semantic equivalence",
        "present_in_both": sorted(old_active & new_active),
        "present_only_in_2_23": sorted(new_active - old_active),
        "present_only_in_3_10": sorted(old_active - new_active),
        "2_23_explicit_direct_returns": sorted(new_targets.keys() - new_active),
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("archive", type=Path)
    parser.add_argument(
        "--reference", type=Path,
        default=Path(__file__).resolve().parent.parent / "research/variax-310-dispatch.json",
    )
    parser.add_argument("--check", type=Path)
    args = parser.parse_args()
    try:
        result = inventory(args.archive.read_bytes(), json.loads(args.reference.read_text()))
        if args.check is None:
            print(json.dumps(result, indent=2))
        elif json.loads(args.check.read_text()) != result:
            raise ValueError(f"inventory differs from {args.check}")
        else:
            print("PASS: dispatch intersections and differences")
    except (KeyError, OSError, ValueError) as error:
        parser.exit(1, f"{parser.prog}: {error}\n")


if __name__ == "__main__":
    main()
