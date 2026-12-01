"""Compare 2.23 stored programs with a private Workbench HD 2.15 factory bundle."""

import argparse
import hashlib
import json
from pathlib import Path
import struct

from map_jtv_container import ARCHIVE_SHA256, parse
from map_jtv_programs import PROGRAM_BYTES, SECTOR_BYTES, name_of

ASSET_SHA256 = "80286d1101f879affe3ebacc629d229e9690d9f0febd829778ca5a9baab9cfd3"
BUNDLE_SHA256 = "aa39230491ceee7f49db8b1b7aca0d721ab6654d2b433b4e512b81d76fa48d1f"
BODY_WORDS = {8: 999, 1: 1000, 3: 1002, 4: 1003}
PICKUP_GROUPS = (b"PUP1", b"PUP2", b"PUP3")
PICKUP_SELECT = {
    (1, 0, 0): 1, (0, 1, 0): 2, (0, 0, 1): 3,
    (1, 1, 0): 4, (1, 0, 1): 5, (0, 1, 1): 6,
}


def chunks(data, start, end, *, pad=True):
    while start < end:
        if start + 8 > end:
            raise ValueError("incomplete IFF chunk header")
        tag, length = struct.unpack_from(">4sI", data, start)
        body = start + 8
        stop = body + length
        next_chunk = stop + (length % 2 if pad else 0)
        if next_chunk > end:
            raise ValueError("IFF child exceeds parent")
        if tag in (b"FORM", b"LIST") and length < 4:
            raise ValueError("truncated IFF form/list type")
        yield tag, body, stop
        start = next_chunk


def find_presets(data, start, end):
    for tag, body, stop in chunks(data, start, end):
        if tag == b"FORM" and data[body:body + 4] == b"WB2P":
            yield body + 4, stop
        elif tag in (b"FORM", b"LIST"):
            yield from find_presets(data, body + 4, stop)


def collect_fields(data, start, end, lists):
    for tag, body, stop in chunks(data, start, end):
        if tag == b"LIST":
            kind = data[body:body + 4]
            lists[kind] = list(chunks(data, body + 4, stop))
            collect_fields(data, body + 4, stop, lists)


def integer_fields(bundle, fields):
    result = {}
    for tag, begin, stop in fields:
        if tag == b"PARM" and stop - begin == 12:
            parameter, kind, value = struct.unpack_from(">III", bundle, begin)
            if kind == 0:
                result[parameter] = value
    return result


def loaded_word(program, address):
    offset = (address - 0x1117) * 3
    return int.from_bytes(program[offset:offset + 3], "little")


def associate(mapping, host_id, code):
    if mapping.setdefault(host_id, code) != code:
        raise ValueError(f"inconsistent firmware code for host ID {host_id:#010x}")


def compare(archive, bundle):
    if hashlib.sha256(bundle).hexdigest() != BUNDLE_SHA256:
        raise ValueError("expected the exact Workbench HD 2.15 factory bundle")
    _, regions, data = parse(archive)
    _, _, offset, _ = next(region for region in regions if region[0] == 1)
    presets = list(find_presets(bundle, 0, len(bundle)))
    if len(presets) != 60:
        raise ValueError("unexpected factory bundle program count")

    group_counts = {}
    pickup_codes = {}
    body_codes = {}
    for index, (start, end) in enumerate(presets):
        groups = {}
        collect_fields(bundle, start, end, groups)
        names = [bundle[a:b] for tag, a, b in groups[b"META"] if tag == b"INAM"]
        program_offset = offset + index * SECTOR_BYTES
        program = data[program_offset:program_offset + PROGRAM_BYTES]
        if len(names) != 1 or names[0].split(b"\0", 1)[0].decode("ascii") != name_of(program):
            raise ValueError(f"program name mismatch at index {index}")
        body_fields = integer_fields(bundle, groups[b"BODY"])
        for parameter, word in BODY_WORDS.items():
            if loaded_word(program, 0x1117 + word) != body_fields[parameter]:
                raise ValueError(f"body parameter {parameter} differs at index {index}")
        associate(body_codes, body_fields[0], loaded_word(program, 0x1544))
        pickup_fields = [integer_fields(bundle, groups[key]) for key in PICKUP_GROUPS]
        enabled = tuple(fields[1] for fields in pickup_fields)
        if loaded_word(program, 0x14FD) != PICKUP_SELECT[enabled]:
            raise ValueError(f"pickup selector differs at index {index}")
        for position, fields in enumerate(pickup_fields):
            associate(pickup_codes, fields[0], loaded_word(program, 0x14A0 + position))
        counts = {key.decode("ascii"): sum(tag == b"PARM" for tag, _, _ in fields)
                  for key, fields in groups.items()
                  if any(tag == b"PARM" for tag, _, _ in fields)}
        if not group_counts:
            group_counts = counts
        if group_counts != counts:
            raise ValueError(f"parameter group counts differ at index {index}")
    if len(body_codes) != 23 or len(set(body_codes.values())) != 23:
        raise ValueError("expected 23 one-to-one body associations")
    if len(pickup_codes) != 32 or len(set(pickup_codes.values())) != 32:
        raise ValueError("expected 32 one-to-one pickup associations")

    return {
        "bundle_sha256": BUNDLE_SHA256,
        "matching_names_in_order": len(presets),
        "matching_integer_body_fields_per_program": BODY_WORDS,
        "parameter_counts_by_host_group": group_counts,
        "body_code_address": "Y:0x1544",
        "body_codes_by_host_id": {f"{key:#010x}": value for key, value in sorted(body_codes.items())},
        "pickup_code_addresses": ["Y:0x14A0", "Y:0x14A1", "Y:0x14A2"],
        "pickup_codes_by_host_id": {f"{key:#010x}": value for key, value in sorted(pickup_codes.items())},
        "pickup_enable_selector_address": "Y:0x14FD",
        "matching_pickup_enable_selectors": len(presets),
    }


def compare_assets(factory, asset):
    if hashlib.sha256(asset).hexdigest() != ASSET_SHA256:
        raise ValueError("expected the exact Workbench HD 2.15 asset catalog")
    [(tag, start, end)] = chunks(asset, 0, len(asset), pad=False)
    if tag != b"FORM" or asset[start:start + 4] != b"WB2A":
        raise ValueError("expected a FORM/WB2A asset catalog")

    catalog = {}
    for tag, start, end in chunks(asset, start + 4, end, pad=False):
        if tag != b"LIST" or asset[start:start + 4] != b"MDEF":
            continue
        [(begin, stop)] = (
            (begin, stop) for tag, begin, stop in chunks(asset, start + 4, end, pad=False)
            if tag == b"MINF"
        )
        host_id = f"{struct.unpack_from('>I', asset, begin)[0]:#010x}"
        name = asset[begin + 4:stop].rstrip(b"\0").decode("ascii")
        if host_id in catalog or not name:
            raise ValueError(f"invalid asset entry for {host_id}")
        catalog[host_id] = name
    if len(catalog) != 58:
        raise ValueError("expected 58 named asset entries")

    associations = {}
    for kind in ("body", "pickup"):
        for host_id, code in factory[f"{kind}_codes_by_host_id"].items():
            associations[host_id] = {"kind": kind, "firmware_code": code}
    if associations.keys() - catalog.keys():
        raise ValueError("factory bundle references an unknown catalog entry")

    return {
        "archive_sha256": ARCHIVE_SHA256,
        "asset_sha256": ASSET_SHA256,
        "bundle_sha256": BUNDLE_SHA256,
        "matching_presets": factory["matching_names_in_order"],
        "scope": "AST names matched through the 60 paired factory presets; null means unpaired",
        "assets_by_host_id": {
            host_id: {"name": name, "factory_association": associations.get(host_id)}
            for host_id, name in sorted(catalog.items())
        },
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("archive", type=Path)
    parser.add_argument("factory_bundle", type=Path)
    parser.add_argument("--assets", type=Path)
    parser.add_argument("--check", type=Path)
    args = parser.parse_args()
    try:
        report = compare(args.archive.read_bytes(), args.factory_bundle.read_bytes())
        if args.assets:
            report = compare_assets(report, args.assets.read_bytes())
        output = json.dumps(report, indent=2) + "\n"
        if args.check:
            if args.check.read_text() != output:
                raise ValueError(f"index differs from {args.check}")
        else:
            print(output, end="")
    except (KeyError, OSError, ValueError, struct.error) as error:
        parser.exit(1, f"{parser.prog}: {error}\n")


if __name__ == "__main__":
    main()
