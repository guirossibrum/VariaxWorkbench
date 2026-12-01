"""Index POD X3 image blocks and recompute each block word-sum.

From file offset 0x18 through the end of the image, both archives are a
chain of 0x24-byte headers. The word at header+0x14 is the sum, modulo
2^32, of the payload's big-endian 32-bit words. The payload starts at
header+0x24 and contains the word count stored at header+0x10.

A tone inside a preset bank is 0x800 bytes. Its first 16 bytes are the
name, stored with the four bytes of each 32-bit word reversed. This script
does not call a per-tone word a checksum: no single aligned word is the
sum of the other words for every tone.
"""

import argparse
import hashlib
import json
from pathlib import Path
import struct

from map_x3_container import BEAN_SHA256, LIVE_SHA256, parse_archive

HEADER = 0x24
TONE = 0x800


def word(image, offset):
    return struct.unpack_from(">I", image, offset)[0]


def word_sum(image, offset, count):
    total = 0
    for index in range(count):
        total = (total + word(image, offset + 4 * index)) & 0xFFFFFFFF
    return total


def tone_name(image, offset):
    raw = bytearray()
    for index in range(0, 16, 4):
        raw += image[offset + index:offset + index + 4][::-1]
    text = bytes(raw).split(b"\x00", 1)[0].rstrip(b" ")
    if len(text) < 3 or not text[:1].isalnum():
        return None
    if any(byte < 32 or byte >= 127 for byte in text):
        return None
    return text.decode("ascii")


def blocks(image, version):
    found = []
    offset = 0x18
    if word(image, offset + 4) != version:
        raise ValueError("block chain does not start at file 0x18")
    while offset < len(image):
        if word(image, offset + 4) != version or word(image, offset + 0x0C) != 4:
            raise ValueError(f"block header at {offset:#x} failed the structural check")
        if word(image, offset + 0x20) != 0:
            raise ValueError(f"block header at {offset:#x} is not zero at +0x20")
        count = word(image, offset + 0x10)
        payload = offset + HEADER
        if count == 0 or payload + count * 4 > len(image):
            raise ValueError(f"block at {offset:#x} does not fit")
        stored = word(image, offset + 0x14)
        total = word_sum(image, payload, count)
        if stored != total:
            raise ValueError(f"block at {offset:#x} word-sum {total:#x} != stored {stored:#x}")
        payload_bytes = image[payload:payload + count * 4]
        name = tone_name(image, payload)
        tone_count = None
        last_name = None
        if count * 4 % TONE == 0 and name is not None:
            tone_count = count * 4 // TONE
            last_name = tone_name(image, payload + (tone_count - 1) * TONE)
        found.append({
            "file_offset": f"0x{offset:x}",
            "id": f"0x{word(image, offset):x}",
            "version_word": f"0x{version:08x}",
            "word_at_0x08": f"0x{word(image, offset + 0x08):x}",
            "word_count": f"0x{count:x}",
            "checksum": f"0x{stored:08x}",
            "checksum_matches_be_word_sum": True,
            "payload_sha256": hashlib.sha256(payload_bytes).hexdigest(),
            "tone_records": tone_count,
            "first_tone_name": name,
            "last_tone_name": last_name,
        })
        offset = payload + count * 4
    if offset != len(image):
        raise ValueError("block chain does not end at the image")
    return found


def per_tone_word_sum_offset(image, preset_blocks):
    """Return an offset that completes the word-sum of every tone, or None."""
    tones = []
    for block in preset_blocks:
        if block["tone_records"] is None:
            continue
        start = int(block["file_offset"], 16) + HEADER
        for index in range(block["tone_records"]):
            base = start + index * TONE
            tones.append([word(image, base + 4 * slot) for slot in range(TONE // 4)])
    if not tones:
        raise ValueError("no tone records")
    width = TONE // 4
    for field in range(width):
        if all(((sum(row) - row[field]) & 0xFFFFFFFF) == row[field] for row in tones):
            return field * 4
    return None


def image_side(blob, digest, version):
    _record, image = parse_archive(blob, digest)
    counted = word(image, 0x44)
    stored = word(image, 0x48)
    summed = word_sum(image, 0x4C, counted)
    if summed != stored:
        raise ValueError("L6IA word at 0x48 is not the word-count sum from 0x4C")
    found = blocks(image, version)
    return {
        "image_bytes": len(image),
        "l6ia_word_0x44_counted_as_words": f"0x{counted:x}",
        "l6ia_word_0x48": f"0x{stored:08x}",
        "l6ia_word_0x48_matches_that_many_be_words_from_0x4c": True,
        "per_tone_word_sum_field_offset": per_tone_word_sum_offset(image, found),
        "blocks": found,
    }


def catalog(bean_blob, live_blob):
    bean = image_side(bean_blob, BEAN_SHA256, 0x02000000)
    live = image_side(live_blob, LIVE_SHA256, 0x02010000)
    if [block["id"] for block in bean["blocks"]] != [block["id"] for block in live["blocks"]]:
        raise ValueError("bean and live block ids differ")
    for bean_block, live_block in zip(bean["blocks"], live["blocks"]):
        same = bean_block["payload_sha256"] == live_block["payload_sha256"]
        bean_block["payload_matches_live"] = same
        live_block["payload_matches_bean"] = same
        if bean_block["tone_records"] is not None and not same:
            raise ValueError(f"preset bank {bean_block['id']} payloads differ")
    return {
        "audit": "POD X3 image block word-sums",
        "issue": 502,
        "algorithm": (
            "The u32 at header+0x14 is the sum, modulo 2^32, of the "
            "big-endian u32 words in the payload. The payload starts at "
            "header+0x24. Its length is the u32 at header+0x10."
        ),
        "header_bytes": HEADER,
        "tone_record_bytes": TONE,
        "bean": bean,
        "live": live,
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
            raise ValueError(f"block index differs from {args.check}")
        else:
            print("PASS: POD X3 block word-sums")
    except (OSError, ValueError, struct.error, json.JSONDecodeError) as error:
        parser.exit(1, f"{parser.prog}: {error}\n")


if __name__ == "__main__":
    main()
