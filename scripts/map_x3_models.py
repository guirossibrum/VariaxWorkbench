"""Index POD X3 model-name records in the bean and live firmware images.

Names and kind tags are stored with the four bytes of each 32-bit word reversed.
The L6TH marker and the numeric header words are stored big-endian, in file order.
"""

import argparse
import json
from pathlib import Path
import struct

from map_x3_container import BEAN_SHA256, LIVE_SHA256, inventory, parse_archive

KINDS = ("Amp:", "Preamp:", "Mod:", "Delay:", "Reverb:",
         "Distortion:", "Dynamics:", "Wah:", "Filter:")


def word_swap(image):
    size = len(image) - (len(image) % 4)
    out = bytearray(size)
    for offset in range(0, size, 4):
        out[offset:offset + 4] = image[offset:offset + 4][::-1]
    return bytes(out)


def model_records(image):
    swapped = word_swap(image)
    found = []
    for kind in KINDS:
        token = kind.encode("ascii")
        cursor = 0
        while True:
            offset = swapped.find(token, cursor)
            if offset < 0:
                break
            cursor = offset + 1
            if offset < 16 or offset + len(token) + 8 > len(swapped):
                continue
            identifier, second, third, fourth = struct.unpack_from(">4I", image, offset - 16)
            if fourth != 0 or not 1 <= second <= 4 or not 1 <= third <= 32:
                continue
            if swapped[offset + len(token):offset + len(token) + 8] != b"\x00" * 8:
                continue
            name_at = offset + len(token)
            while name_at < len(swapped) and swapped[name_at] == 0:
                name_at += 1
            if not 8 < name_at - offset <= 48:
                continue
            end = name_at
            while end < len(swapped) and 32 <= swapped[end] < 127:
                end += 1
            name = swapped[name_at:end].decode("ascii")
            if len(name) < 3 or not name[0].isalnum():
                continue
            found.append({
                "kind": kind[:-1],
                "id_be": f"0x{identifier:08x}",
                "header_word_1": second,
                "header_word_2": third,
                "bean_file_offset": offset,
                "name": name,
            })
    found.sort(key=lambda record: record["bean_file_offset"])
    if len(found) != len({(record["kind"], record["bean_file_offset"]) for record in found}):
        raise ValueError("duplicate model-record offset")
    return found


def l6th(image):
    offset = image.find(b"L6TH")
    if offset < 0 or image.find(b"L6TH", offset + 4) >= 0:
        raise ValueError("expected one L6TH marker")
    words = [struct.unpack_from(">I", image, offset + 4 * index)[0] for index in range(8)]
    swapped = word_swap(image[offset:offset + 96])
    name_at = swapped.find(b"TNG ")
    if name_at < 0:
        raise ValueError("L6TH block has no TNG name")
    end = name_at
    while end < len(swapped) and 32 <= swapped[end] < 127:
        end += 1
    return {
        "file_offset": offset,
        "be_words": [f"0x{word:08x}" for word in words],
        "name": swapped[name_at:end].decode("ascii"),
        "unidentified_16_bytes_before_marker": image[offset - 16:offset].hex(),
    }


def catalog(bean_blob, live_blob):
    described = inventory(bean_blob, live_blob)
    _, bean = parse_archive(bean_blob, BEAN_SHA256)
    _, live = parse_archive(live_blob, LIVE_SHA256)
    bean_records = model_records(bean)
    live_records = model_records(live)
    if len(bean_records) != len(live_records):
        raise ValueError("bean and live model counts differ")
    shift = described["comparison"]["image_byte_delta_live_minus_bean"]
    records = []
    families = {}
    for bean_record, live_record in zip(bean_records, live_records):
        if bean_record["kind"] != live_record["kind"] or bean_record["name"] != live_record["name"]:
            raise ValueError("model name sequence differs between bean and live")
        if bean_record["id_be"] != live_record["id_be"]:
            raise ValueError("model id sequence differs between bean and live")
        if live_record["bean_file_offset"] - bean_record["bean_file_offset"] != shift:
            raise ValueError("a model record did not move by the image growth")
        families.setdefault(bean_record["kind"], {})
        family = int(bean_record["id_be"], 16) >> 16
        families[bean_record["kind"]][f"0x{family:04x}"] = (
            families[bean_record["kind"]].get(f"0x{family:04x}", 0) + 1
        )
        records.append({
            "kind": bean_record["kind"],
            "id_be": bean_record["id_be"],
            "header_word_1": bean_record["header_word_1"],
            "header_word_2": bean_record["header_word_2"],
            "name": bean_record["name"],
            "bean_file_offset": f"0x{bean_record['bean_file_offset']:x}",
            "live_file_offset": f"0x{live_record['bean_file_offset']:x}",
        })
    bean_set = l6th(bean)
    live_set = l6th(live)
    if live_set["file_offset"] - bean_set["file_offset"] != shift:
        raise ValueError("L6TH did not move by the image growth")
    if bean_set["name"] != live_set["name"]:
        raise ValueError("model-set name differs")
    return {
        "audit": "POD X3 model-name records",
        "issue": 502,
        "name_encoding": "each 32-bit word has its four bytes reversed",
        "record_count": len(records),
        "live_offset_minus_bean_offset": shift,
        "id_high_halfword_counts": families,
        "l6th": {
            "name": bean_set["name"],
            "bean_file_offset": f"0x{bean_set['file_offset']:x}",
            "live_file_offset": f"0x{live_set['file_offset']:x}",
            "bean_be_words": bean_set["be_words"],
            "live_be_words": live_set["be_words"],
            "bean_unidentified_16_bytes_before_marker": bean_set["unidentified_16_bytes_before_marker"],
            "live_unidentified_16_bytes_before_marker": live_set["unidentified_16_bytes_before_marker"],
        },
        "records": records,
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--bean", type=Path, required=True)
    parser.add_argument("--live", type=Path, required=True)
    parser.add_argument("--check", type=Path)
    args = parser.parse_args()
    try:
        result = catalog(args.bean.read_bytes(), args.live.read_bytes())
        if args.check is None:
            print(json.dumps(result, indent=2))
        elif result != json.loads(args.check.read_text()):
            raise ValueError(f"catalog differs from {args.check}")
        else:
            print("PASS: POD X3 model catalog")
    except (OSError, ValueError, struct.error) as error:
        parser.exit(1, f"{parser.prog}: {error}\n")


if __name__ == "__main__":
    main()
