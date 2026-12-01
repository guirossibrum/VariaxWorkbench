"""Check the POD X3 model crosswalk against the firmware catalog and PODxt names.

The MIDI CC values and Model Gallery headings are manual facts. This script
does not re-read the PDFs. It checks that every firmware model id is present
once, that the name and kind still match research/x3-models.json, and that a
PODxt id is recorded only for an exact NAMES string in models.rs.
"""

import argparse
import json
from pathlib import Path
import re

ROOT = Path(__file__).resolve().parents[1]
MODELS = ROOT / "research" / "x3-models.json"
PODXT = ROOT / "crates" / "line6-devices" / "src" / "family" / "podxt" / "models.rs"
TUPLE = re.compile(r'\((0x[0-9a-fA-F]+),\s*"([^"]*)"\)')


def podxt_names(text):
    found = {}
    for identifier, name in TUPLE.findall(text):
        key = int(identifier, 16)
        if key in found and found[key] != name:
            raise ValueError(f"PODxt id {identifier} has two names")
        found[key] = name
    if len(found) < 100:
        raise ValueError("PODxt NAMES table was not parsed")
    return found


def fold(name):
    """Case and apostrophes only. Hyphens and other letters still have to match."""
    return "".join(char for char in name.casefold() if char not in "'’")


def check(crosswalk, models, podxt):
    catalog = {(row["kind"], row["id_be"]): row["name"] for row in models["records"]}
    if len(catalog) != models["record_count"] or len(catalog) != 218:
        raise ValueError("firmware catalog is not 218 unique kind/id rows")
    seen = set()
    exact_podxt = 0
    for row in crosswalk:
        key = (row["kind"], row["id"])
        if key in seen:
            raise ValueError(f"duplicate crosswalk row {key}")
        seen.add(key)
        if catalog.get(key) != row["name"]:
            raise ValueError(f"name mismatch for {key}")
        midi = row["midi_cc"]
        if midi is not None and not isinstance(midi, int):
            raise ValueError(f"midi_cc for {key} is not an int or null")
        if not isinstance(row["gallery"].get("present"), bool):
            raise ValueError(f"gallery.present missing for {key}")
        podxt_id = row["podxt_id"]
        folded = fold(row["name"])
        if podxt_id is None:
            if any(fold(name) == folded for name in podxt.values()):
                raise ValueError(f"{row['name']} matches a PODxt name but podxt_id is null")
            continue
        identifier = int(podxt_id, 16)
        if fold(podxt.get(identifier, "")) != folded:
            raise ValueError(f"PODxt {podxt_id} is not {row['name']!r}")
        if identifier != int(row["id"], 16):
            raise ValueError(f"PODxt id for {row['name']} differs from the X3 id")
        exact_podxt += 1
    missing = set(catalog) - seen
    if missing:
        raise ValueError(f"crosswalk is missing {sorted(missing)[:3]}")
    return {"records": len(crosswalk), "podxt_exact_name_ids": exact_podxt}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--check", type=Path, required=True)
    args = parser.parse_args()
    try:
        result = check(
            json.loads(args.check.read_text()),
            json.loads(MODELS.read_text()),
            podxt_names(PODXT.read_text()),
        )
        print(
            "PASS: POD X3 model crosswalk "
            f"({result['records']} ids, {result['podxt_exact_name_ids']} PODxt names)"
        )
    except (OSError, ValueError, json.JSONDecodeError) as error:
        parser.exit(1, f"{parser.prog}: {error}\n")


if __name__ == "__main__":
    main()
