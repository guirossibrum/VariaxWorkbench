"""Pin the POD X3 Pro 2.10 archive beside the bean and live 2.01 images.

The 1.21 and 2.00 JSON files stay separate pins. This script reads the Pro
archive plus the bean 2.00 and Live 2.01 archives. Local signature inputs stay in
the ignored file analysis/x3-509/pro-matchers.json. The published
pin has semantic ids, counts, hashes, and locations. The bean dispatcher
signatures are absent here, so the handler fixture is not started.
"""

import argparse
import hashlib
import json
import struct
import sys
from pathlib import Path

from map_x3_banks import blocks, word
from map_x3_container import BEAN_SHA256, LIVE_SHA256, VECTOR_RUN, parse_archive
from map_x3_models import model_records

PRO_SHA256 = "87ba3da5e38338e2804aed360b14f1385af7bb779e7da995fa17624a43507f1e"
PRO_MD5 = "186b2996fa62051bbb09705374bc421b"
PRO_BYTES = 682550
PRODUCT = "0x000c0002"
VERSION = "0x02100000"
IMAGE_BYTES = 3366900
COPY_DELTA = 0x3C000
SPAN = 0x349C8
HIGH_VEC = 0x4C
LOW_VEC = 0x34A14
BOUNDARY = 0x349E0
RESET_LITERALS = (0x80040064, 0x80004064)
FILE_WORD_1C_SHA256 = "d2febf3079d64fcc48205885b66974fbecac6162a3e75761b082c228e364dd7e"
OTHER_PAIRS_SHA256 = "3f052c9dcc967bb411bb801ed725a293122f9da17726ef37342d637f641ad9e7"
HEADER_AT = 0x693A8
TONE = 0x800
MATCHERS = Path(__file__).resolve().parents[1] / "analysis" / "x3-509" / "pro-matchers.json"
BANK_HITS = {
    "0x2": (0x693CC, 0x29D02C),
    "0xe": (0x693CC, 0x29D02C),
    "0x3": (0xE93F0,),
    "0x4": (0x107414,),
    "0x5": (0x125438,),
    "0x6": (0x13945C,),
    "0x7": (0x161480,),
    "0x8": (0x17F4A4,),
    "0x9": (0x19D4C8,),
    "0xa": (0x1AC4EC,),
    "0xb": (0x1D4510,),
}


def load_matchers():
    if not MATCHERS.is_file():
        raise ValueError(f"local matcher file is missing: {MATCHERS}")
    data = json.loads(MATCHERS.read_text())
    strings = data.get("strings")
    sequences = data.get("sequences")
    immediates = data.get("immediates")
    if not isinstance(strings, list) or not strings:
        raise ValueError("matcher file has no string rows")
    if not isinstance(sequences, list) or not sequences:
        raise ValueError("matcher file has no sequence rows")
    if not isinstance(immediates, list) or not immediates:
        raise ValueError("matcher file has no immediate rows")
    seen = set()
    for item in strings:
        ident = item["id"]
        if ident in seen or not isinstance(item["run"], str):
            raise ValueError(f"matcher string row {ident} is not usable")
        seen.add(ident)
        # The ignored matcher uses its historical key; the input is not rewritten.
        for key in ("pro", "bean_2_00", "live_2_00"):
            if not isinstance(item[key], int):
                raise ValueError(f"matcher string row {ident} has a bad count")
    for item in sequences:
        words = item["halfwords"]
        if not words or any(not isinstance(value, int) or value < 0 or value > 0xFFFF for value in words):
            raise ValueError(f"matcher sequence {item['id']} is not a halfword list")
    for item in immediates:
        if not isinstance(item["word"], int) or item["word"] < 0 or item["word"] > 0xFFFFFFFF:
            raise ValueError(f"matcher immediate {item['id']} is not a word")
    return data


def word_swap(blob):
    size = len(blob) - (len(blob) % 4)
    out = bytearray(size)
    for offset in range(0, size, 4):
        out[offset:offset + 4] = blob[offset:offset + 4][::-1]
    return bytes(out)


def full_string_counts(blob):
    counts = {}
    current = bytearray()

    def flush():
        if len(current) >= 4:
            text = bytes(current).decode("ascii")
            counts[text] = counts.get(text, 0) + 1
        current.clear()

    for byte in blob:
        if 32 <= byte < 127:
            current.append(byte)
        else:
            flush()
    flush()
    return counts


def halfwords(blob):
    size = len(blob) - (len(blob) % 4)
    found = []
    for offset in range(0, size, 4):
        value = struct.unpack_from(">I", blob, offset)[0]
        found.append(value & 0xFFFF)
        found.append((value >> 16) & 0xFFFF)
    return found


def sequence_count(halves, sequence):
    width = len(sequence)
    total = 0
    for index in range(len(halves) - width + 1):
        if all(halves[index + step] == item for step, item in enumerate(sequence)):
            total += 1
    return total


def sequence_set_sha256(sequences):
    """Hash the ignored signature lists. The pin stores this digest, not the lists."""
    digest = hashlib.sha256()
    for item in sequences:
        words = item["halfwords"]
        digest.update(struct.pack(">H", len(words)))
        digest.update(struct.pack(f">{len(words)}H", *words))
    return digest.hexdigest()


def vector_runs(image):
    found = []
    cursor = 0
    while True:
        offset = image.find(VECTOR_RUN, cursor)
        if offset < 0:
            return found
        if offset % 4 == 0:
            found.append(offset)
        cursor = offset + 4


def payload(image, block):
    start = int(block["file_offset"], 16) + 0x24
    return image[start:start + block["tone_records"] * TONE]


def find_all(blob, needle):
    found = []
    cursor = 0
    while True:
        offset = blob.find(needle, cursor)
        if offset < 0:
            return found
        found.append(offset)
        cursor = offset + 1


def copy_differences(image):
    same = relocated = 0
    interior = []
    boundary = []
    digest = hashlib.sha256()
    for offset in range(0, SPAN, 4):
        high = word(image, HIGH_VEC + offset)
        low = word(image, LOW_VEC + offset)
        if high == low:
            same += 1
            continue
        if (high - low) & 0xFFFFFFFF == COPY_DELTA or (low - high) & 0xFFFFFFFF == COPY_DELTA:
            relocated += 1
            continue
        file_offset = HIGH_VEC + offset
        digest.update(struct.pack(">III", file_offset, high, low))
        if file_offset >= BOUNDARY:
            boundary.append(f"0x{file_offset:x}")
        else:
            interior.append(f"0x{file_offset:x}")
    return same, relocated, interior, boundary, digest.hexdigest()


def key_of(record):
    return (record["kind"], record["id_be"], record["name"])


def preset_header(image, bean_block, live_block):
    """Relate one Pro header to the pinned 256-tone bank. Do not emit its words."""
    if bean_block["checksum"] != live_block["checksum"]:
        raise ValueError("bean and live 256-tone checksums diverged")
    pinned = int(bean_block["checksum"], 16)
    bank_id = int(bean_block["id"], 16)
    low_at = LOW_VEC + (0x349F4 - HIGH_VEC)
    if word(image, low_at) != pinned or word(image, HEADER_AT + 0x14) != pinned:
        raise ValueError("Pro checksum field does not match the pinned 256-tone bank")
    if word(image, HEADER_AT) != bank_id:
        raise ValueError("Pro header id does not match bean bank 0x2")
    if word(image, HEADER_AT + 4) == 0x02100000:
        raise ValueError("Pro header version field became the HEAD version")
    if word(image, HEADER_AT + 0x0C) != 4 or word(image, HEADER_AT + 0x20) != 0:
        raise ValueError("Pro header failed the published structural checks")
    if word(image, HEADER_AT + 0x10) * 4 != bean_block["tone_records"] * TONE:
        raise ValueError("Pro header count does not match the 256-tone payload")
    return {
        "header_file_offset": "0x693a8",
        "boundary_low_file_offset": "0x693bc",
        "header_id_matches_bean_bank_0x2": True,
        "version_field_equals_head_version": False,
        "published_structural_checks_hold": True,
        "checksum_equals_pinned_bean_and_live_256_tone_bank": True,
        "payload_word_count_matches_tone_records": True,
    }


def dispatcher_counts(image):
    """Count ignored bean dispatcher signatures. A nonzero count is a new entry."""
    matchers = load_matchers()
    halves = halfwords(image)
    rows = []
    for item in matchers["sequences"]:
        count = sequence_count(halves, tuple(item["halfwords"]))
        if count:
            raise ValueError(f"Pro gained dispatcher sequence {item['id']}")
        rows.append({"id": item["id"], "count": 0})
    immediates = []
    for item in matchers["immediates"]:
        if image.count(struct.pack(">I", item["word"])):
            raise ValueError(f"Pro contains immediate {item['id']}")
        immediates.append({"id": item["id"], "count": 0})
    return {
        "sequences": rows,
        "sequence_set_sha256": sequence_set_sha256(matchers["sequences"]),
        "immediate_counts": immediates,
    }


def label_rows(image, bean, live):
    matchers = load_matchers()
    counts = {name: full_string_counts(word_swap(blob)) for name, blob in
              (("pro", image), ("bean", bean), ("live", live))}
    rows = []
    seen = set()
    for item in matchers["strings"]:
        ident = item["id"]
        if ident in seen:
            raise ValueError(f"duplicate label id {ident}")
        seen.add(ident)
        found = tuple(counts[name].get(item["run"], 0) for name in ("pro", "bean", "live"))
        expected = (item["pro"], item["bean_2_00"], item["live_2_00"])
        if found != expected:
            raise ValueError(f"label {ident} counts {found} moved")
        rows.append({
            "id": ident,
            "text_sha256": hashlib.sha256(item["run"].encode("utf-8")).hexdigest(),
            "pro": found[0],
            "bean_2_00": found[1],
            "live_2_01": found[2],
        })
    return rows


def catalog(pro_blob, bean_blob, live_blob):
    if len(pro_blob) != PRO_BYTES or hashlib.md5(pro_blob).hexdigest() != PRO_MD5:
        raise ValueError("Pro archive length or MD5 moved")
    meta, image = parse_archive(pro_blob, PRO_SHA256)
    if meta["product_id"] != PRODUCT or meta["version_word"] != VERSION:
        raise ValueError("Pro HEAD product or version moved")
    if meta["image_bytes"] != IMAGE_BYTES or image[0x40:0x44] != b"0210":
        raise ValueError("Pro image size or ASCII version moved")
    file_word_1c = image[0x1C:0x20]
    if hashlib.sha256(file_word_1c).hexdigest() != FILE_WORD_1C_SHA256:
        raise ValueError("Pro word at file 0x1C moved")
    if word(image, 0x1C) == 0x02100000:
        raise ValueError("Pro grew a HEAD-version block chain at file 0x18")
    counted = word(image, 0x44)
    from map_x3_banks import word_sum
    if word_sum(image, 0x4C, counted) != word(image, 0x48):
        raise ValueError("Pro L6IA word at 0x48 is not the word sum")
    runs = vector_runs(image)
    if runs[:2] != [HIGH_VEC, LOW_VEC]:
        raise ValueError(f"Pro vector runs moved: {runs}")
    literals = tuple(word(image, offset + 0x20) for offset in (HIGH_VEC, LOW_VEC))
    if literals != RESET_LITERALS:
        raise ValueError("Pro reset literals moved")
    same, relocated, interior, boundary, pair_sha = copy_differences(image)
    if (same, relocated, len(interior), len(boundary)) != (50548, 3299, 17, 10):
        raise ValueError("Pro copy comparison moved")
    if pair_sha != OTHER_PAIRS_SHA256:
        raise ValueError("Pro copy pairs moved")

    bean_meta, bean = parse_archive(bean_blob, BEAN_SHA256)
    live_meta, live = parse_archive(live_blob, LIVE_SHA256)
    pro_models = model_records(image)
    bean_models = {key_of(item) for item in model_records(bean)}
    live_models = {key_of(item) for item in model_records(live)}
    pro_set = {key_of(item) for item in pro_models}
    if len(pro_models) != 218 or pro_set != bean_models or pro_set != live_models:
        raise ValueError("Pro model-name set moved")

    bean_blocks = {row["id"]: row for row in blocks(bean, 0x02000000)}
    live_blocks = {row["id"]: row for row in blocks(live, 0x02010000)}
    header = preset_header(image, bean_blocks["0x2"], live_blocks["0x2"])
    banks = []
    seen = set()
    for ident, offsets in BANK_HITS.items():
        blob = payload(bean, bean_blocks[ident])
        if hashlib.sha256(blob).digest() != hashlib.sha256(payload(live, live_blocks[ident])).digest():
            raise ValueError(f"bean and live preset {ident} diverged")
        hits = tuple(find_all(image, blob))
        if hits != offsets:
            raise ValueError(f"Pro preset {ident} hits moved: {hits}")
        if hits in seen:
            continue
        seen.add(hits)
        banks.append({
            "bean_ids": [key for key, value in BANK_HITS.items() if value == offsets],
            "file_offsets": [f"0x{item:x}" for item in hits],
            "tone_records": bean_blocks[ident]["tone_records"],
            "payload_sha256": bean_blocks[ident]["payload_sha256"],
            "payload_matches_bean_2_00_and_live_2_01": True,
        })

    return {
        "audit": "POD X3 Pro 2.10 index",
        "issue": 509,
        "claim": "static index of semantic labels, counts, hashes, and locations; matcher inputs stay local and ignored; firmware words are omitted; the handler fixture was not started",
        "coverage": "static",
        "matcher_inputs": {"path": "analysis/x3-509/pro-matchers.json", "tracked": False},
        "archive": {
            "file_name": "tngRack_2.10.x3f",
            "sha256": PRO_SHA256,
            "md5": PRO_MD5,
            "bytes": PRO_BYTES,
            "product_id": meta["product_id"],
            "version_word": meta["version_word"],
            "ascii_version": "0210",
            "head_md5": meta["head_md5"],
            "image_bytes": meta["image_bytes"],
            "image_sha256": meta["image_sha256"],
            "file_0x1c_sha256": FILE_WORD_1C_SHA256,
            "file_0x1c_equals_head_version": False,
            "l6ia_word_0x48_matches_be_word_sum": True,
            "vector_file_offsets": ["0x4c", "0x34a14"],
            "reset_literals": [f"0x{item:08x}" for item in RESET_LITERALS],
        },
        "arm_copies": {
            "span_bytes": f"0x{SPAN:x}",
            "relocation_delta": f"0x{COPY_DELTA:x}",
            "equal_words": same,
            "words_differing_by_relocation": relocated,
            "other_pair_sha256": pair_sha,
            "other_high_file_offsets_before_boundary": interior,
            "boundary_file_offset": "0x349e0",
            "other_high_file_offsets_at_boundary": boundary,
            "preset_header": header,
        },
        "models": {
            "count": 218,
            "matches_bean_2_00": True,
            "matches_live_2_01": True,
            "names_only_in_pro": [],
        },
        "preset_banks": banks,
        "dispatcher": {
            **dispatcher_counts(image),
            "unicorn_started": False,
            "reason": "each signature count is zero, so the #509 fixture has no Pro entry to call",
        },
        "labels": label_rows(image, bean, live),
        "compared_archives": {
            "bean_2_00_sha256": bean_meta["archive_sha256"],
            "live_2_01_sha256": live_meta["archive_sha256"],
        },
    }


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--pro", type=Path, required=True)
    parser.add_argument("--bean", type=Path, required=True)
    parser.add_argument("--live", type=Path, required=True)
    parser.add_argument("--check", type=Path)
    args = parser.parse_args(argv)
    try:
        result = catalog(args.pro.read_bytes(), args.bean.read_bytes(), args.live.read_bytes())
        if args.check is None:
            print(json.dumps(result, indent=2))
        elif result != json.loads(args.check.read_text()):
            raise ValueError(f"catalog differs from {args.check}")
        else:
            print("PASS: POD X3 Pro 2.10 index")
    except (OSError, ValueError, struct.error, json.JSONDecodeError, UnicodeError) as error:
        parser.exit(1, f"{parser.prog}: {error}\n")


if __name__ == "__main__":
    sys.exit(main())
