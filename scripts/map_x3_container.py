"""Index the private POD X3 and POD X3 Live archives without exporting image bytes.

The two archives are the owner-fetched Line 6 Updater files tngbean.x3f and
tnglive.x3f. Product ids 0x000C0000 and 0x000C0001 are the words in HEAD.
Display names POD X3 and POD X3 Live are the audit's labels for those ids.
"""

import argparse
import hashlib
import json
from pathlib import Path
import struct
import zlib

BEAN_SHA256 = "9b7dcb2c2561a36125a226d5c934ccbfe49c746dd982e0f38cc677427ac1d6c6"
LIVE_SHA256 = "b884ec51b17adb9fa9eaa17cf54dc586daff788f7a8a6ecfa171607e0f12a2d4"
VECTOR = 0xE59FF018
VECTOR_RUN = struct.pack(">I", VECTOR) * 5
RELOCATION_DELTA = 0x0003C000
RESET_WINDOW = 0x100


def parse_archive(blob, expected_sha256):
    digest = hashlib.sha256(blob).hexdigest()
    if digest != expected_sha256:
        raise ValueError("archive SHA-256 does not match the pinned X3 image")
    if len(blob) < 12 or struct.unpack_from(">4sI4s", blob) != (b"FORM", len(blob) - 8, b"L6FF"):
        raise ValueError("invalid FORM/L6FF envelope")

    cursor = 12
    head = data = None
    regions = []
    chunks = []
    while cursor < len(blob):
        tag, size = struct.unpack_from(">4sI", blob, cursor)
        end = cursor + 8 + size
        if end + (size & 1) > len(blob):
            raise ValueError("chunk extends past the FORM boundary")
        payload = blob[cursor + 8:end]
        chunks.append({"tag": tag.decode("ascii"), "offset": cursor, "bytes": size})
        if tag == b"HEAD" and len(payload) == 52 and head is None:
            head = payload
        elif tag == b"dinf" and len(payload) == 16:
            regions.append(struct.unpack(">4I", payload))
        elif tag == b"data" and data is None:
            data = payload
        else:
            raise ValueError("unexpected chunk tag, size, or repetition")
        cursor = end + (size & 1)
    if cursor != len(blob) or head is None or data is None or len(regions) != 1:
        raise ValueError("expected one HEAD, one dinf, one data chunk, and no tail")

    fmt, version, product, compression, image_length = struct.unpack_from(">5I", head)
    md5 = head[20:36]
    if fmt != 0x00010000 or compression != 1:
        raise ValueError("expected format 0x00010000 and zlib compression")
    if any(head[36:52]):
        raise ValueError("expected a zero reserved HEAD tail")
    image = zlib.decompress(data)
    if len(image) != image_length or hashlib.md5(image).digest() != md5:
        raise ValueError("image length or MD5 does not match HEAD")
    region_type, region_version, offset, size = regions[0]
    if (region_type, region_version, offset, size) != (0, version, 0, len(image)):
        raise ValueError("the single region does not cover the image")
    if not image.startswith(b"L6IA"):
        raise ValueError("image does not start with L6IA")
    return {
        "archive_bytes": len(blob),
        "archive_sha256": digest,
        "chunks": chunks,
        "format_version": f"0x{fmt:08x}",
        "version_word": f"0x{version:08x}",
        "product_id": f"0x{product:08x}",
        "compression_code": compression,
        "head_image_length": image_length,
        "head_md5": md5.hex(),
        "head_md5_matches_image": True,
        "head_reserved_all_zero": True,
        "data_bytes": len(data),
        "image_bytes": len(image),
        "image_sha256": hashlib.sha256(image).hexdigest(),
        "regions": [{
            "type_raw": region_type,
            "version_word": f"0x{region_version:08x}",
            "offset_in_image": offset,
            "bytes": size,
            "sha256": hashlib.sha256(image).hexdigest(),
        }],
    }, image


def l6ia_fields(image):
    words = [struct.unpack_from(">I", image, 4 * index)[0] for index in range(1, 19)]
    ascii_version = image[0x40:0x44]
    if not ascii_version.isdigit():
        raise ValueError("L6IA ASCII version is not four digits")
    length_minus_4 = words[16]
    declared = words[9]
    if declared != length_minus_4 + 4:
        raise ValueError("L6IA words at 0x28 and 0x44 do not differ by 4")
    body = image[0x4C:0x4C + length_minus_4]
    if len(body) != length_minus_4:
        raise ValueError("L6IA length field overruns the image")
    words_le = [int.from_bytes(body[offset:offset + 4], "little")
                for offset in range(0, len(body) - 3, 4)]
    words_be = [int.from_bytes(body[offset:offset + 4], "big")
                for offset in range(0, len(body) - 3, 4)]
    tried = {
        "sum_of_bytes_mod_2_32": sum(body) & 0xFFFFFFFF,
        "zlib_crc32": zlib.crc32(body) & 0xFFFFFFFF,
        "md5_first_be_u32": int.from_bytes(hashlib.md5(body).digest()[:4], "big"),
        "sum_of_le_u32_mod_2_32": sum(words_le) & 0xFFFFFFFF,
        "sum_of_be_u32_mod_2_32": sum(words_be) & 0xFFFFFFFF,
    }
    return {
        "magic": "L6IA",
        "be_words_0x04_through_0x48": [f"0x{word:08x}" for word in words],
        "ascii_version": ascii_version.decode("ascii"),
        "word_0x28": f"0x{declared:08x}",
        "word_0x44": f"0x{length_minus_4:08x}",
        "word_0x28_minus_word_0x44": 4,
        "word_0x48": f"0x{words[17]:08x}",
        "word_0x48_matches_tried_functions_of_slice_0x4c": any(
            value == words[17] for value in tried.values()),
        "tried_functions_of_slice_0x4c_for_word_0x44_bytes": {
            name: f"0x{value:08x}" for name, value in tried.items()
        },
        "unidentified_12_bytes_at_0x2c": image[0x2C:0x38].hex(),
    }


def arm_vector_offsets(image):
    found = []
    cursor = 0
    while True:
        offset = image.find(VECTOR_RUN, cursor)
        if offset < 0:
            break
        if offset % 4 == 0 and image[offset + 20:offset + 24] == b"\x00\x00\x00\x00":
            found.append(offset)
        cursor = offset + 4
    if found != sorted(found) or len(found) != 2:
        raise ValueError("expected exactly two ARM vector runs")
    return found


def copy_report(image, vector, base_literal):
    if image[vector:vector + 4] != struct.pack(">I", VECTOR):
        raise ValueError("vector signature moved")
    literals = [struct.unpack_from(">I", image, vector + 0x20 + 4 * index)[0]
                for index in range(6)]
    if literals[0] != base_literal:
        raise ValueError("reset literal does not match this copy")
    load_base = base_literal - 0x48
    if struct.unpack_from(">I", image, vector + 0x48)[0] != 0xE59FD028:
        raise ValueError("word at vector+0x48 is not LDR SP, [PC, #0x28]")
    if struct.unpack_from(">I", image, vector + 0x60)[0] != 0xE12FFF10:
        raise ValueError("word at vector+0x60 is not BX R0")
    stacks = [struct.unpack_from(">I", image, vector + slot)[0] for slot in (0x78, 0x7C)]
    return {
        "vector_file_offset": f"0x{vector:x}",
        "reset_literal": f"0x{base_literal:08x}",
        "load_base_consistent_with_literal": f"0x{load_base:08x}",
        "literals_at_vector_plus_0x20": [f"0x{word:08x}" for word in literals],
        "stack_literals": [f"0x{word:08x}" for word in stacks],
        "ldr_sp_at_vector_plus_0x48": "0xe59fd028",
        "bx_r0_at_vector_plus_0x60": "0xe12fff10",
    }


def relocation(image, start, period):
    high = image[start:start + period]
    low = image[start + period:start + 2 * period]
    matched = []
    other = []
    for offset in range(0, period, 4):
        high_word = struct.unpack_from(">I", high, offset)[0]
        low_word = struct.unpack_from(">I", low, offset)[0]
        if high_word - low_word == RELOCATION_DELTA:
            matched.append(offset)
        elif high_word != low_word:
            other.append({
                "offset_in_copy": f"0x{offset:x}",
                "high_copy_word": f"0x{high_word:08x}",
                "low_copy_word": f"0x{low_word:08x}",
            })
    return {
        "copy_bytes": period,
        "words_differing_by_load_delta": len(matched),
        "load_delta": f"0x{RELOCATION_DELTA:08x}",
        "other_differing_words": other,
    }


def image_record(blob, expected_sha256, label, ascii_version, bases):
    meta, image = parse_archive(blob, expected_sha256)
    fields = l6ia_fields(image)
    if fields["ascii_version"] != ascii_version:
        raise ValueError("ASCII version does not match the pinned image")
    if fields["be_words_0x04_through_0x48"][6] != meta["version_word"]:
        raise ValueError("L6IA version word does not match HEAD")
    vectors = arm_vector_offsets(image)
    starts = [vector - 0x0C for vector in vectors]
    if image[starts[0]:starts[0] + 4] != ascii_version.encode("ascii"):
        raise ValueError("ASCII version is not 12 bytes before the first vector")
    period = starts[1] - starts[0]
    if starts[1] + period > len(image):
        raise ValueError("second ARM copy extends past the image")
    if image[starts[1]:starts[1] + 4] != ascii_version.encode("ascii"):
        raise ValueError("second ASCII version does not start the low copy")
    copies = [copy_report(image, vector, base) for vector, base in zip(vectors, bases)]
    if copies[0]["stack_literals"] != copies[1]["stack_literals"]:
        raise ValueError("the two copies disagree on the stack literals")
    window = image[vectors[0]:vectors[0] + RESET_WINDOW]
    thumb_gate = window.find(bytes.fromhex("e28fc001e12fff1c"))
    meta.update({
        "label": label,
        "l6ia": fields,
        "arm_copies": copies,
        "arm_copy_start": f"0x{starts[0]:x}",
        "arm_period": period,
        "bytes_after_both_copies": len(image) - (starts[0] + 2 * period),
        "relocation": relocation(image, starts[0], period),
        "reset_window_sha256": hashlib.sha256(window).hexdigest(),
        "thumb_interwork_pair_offset_from_vector": (
            None if thumb_gate < 0 else f"0x{thumb_gate:x}"
        ),
        "thumb_cmp_r0_imm_0xf0_byte_pairs_in_one_copy": image[starts[0]:starts[0] + period].count(
            bytes.fromhex("28f0")
        ),
        "manufacturer_sysex_prefix_f0_00_01_0c_count": image.count(bytes.fromhex("f000010c")),
    })
    return meta, image, starts[0], period


def tail_diff(bean, bean_tail, live, live_tail):
    if len(bean) - bean_tail != len(live) - live_tail:
        raise ValueError("tails after the ARM copies differ in length")
    bean_bytes = bean[bean_tail:]
    live_bytes = live[live_tail:]
    version_words = other = 0
    first = None
    for offset in range(0, len(bean_bytes) - 3, 4):
        left = struct.unpack_from(">I", bean_bytes, offset)[0]
        right = struct.unpack_from(">I", live_bytes, offset)[0]
        if left == right:
            continue
        if first is None:
            first = offset
        if (left, right) == (0x02000000, 0x02010000):
            version_words += 1
        else:
            other += 1
    differing_bytes = sum(left != right for left, right in zip(bean_bytes, live_bytes))
    return {
        "tail_bytes": len(bean_bytes),
        "differing_bytes": differing_bytes,
        "differing_aligned_words": version_words + other,
        "words_that_are_only_the_version_increment": version_words,
        "other_differing_aligned_words": other,
        "first_mismatch_offset_in_tail": None if first is None else f"0x{first:x}",
    }


def inventory(bean_blob, live_blob):
    bean, bean_image, bean_start, bean_period = image_record(
        bean_blob, BEAN_SHA256, "POD X3", "0200", (0x80040048, 0x80004048))
    live, live_image, live_start, live_period = image_record(
        live_blob, LIVE_SHA256, "POD X3 Live", "0201", (0x80040048, 0x80004048))
    if bean["product_id"] != "0x000c0000" or live["product_id"] != "0x000c0001":
        raise ValueError("product id is not the pinned X3 pair")
    if bean["version_word"] != "0x02000000" or live["version_word"] != "0x02010000":
        raise ValueError("version word is not the pinned X3 pair")
    growth = live_period - bean_period
    if live["image_bytes"] - bean["image_bytes"] != 2 * growth:
        raise ValueError("image growth is not twice the ARM copy growth")
    if bean_start != live_start:
        raise ValueError("ARM copies do not start at the same file offset")
    comparison = {
        "image_byte_delta_live_minus_bean": live["image_bytes"] - bean["image_bytes"],
        "arm_period_delta": growth,
        "image_delta_equals_two_period_deltas": True,
        "shared_reset_literal_pair": ["0x80040048", "0x80004048"],
        "bean_stack_literals": bean["arm_copies"][0]["stack_literals"],
        "live_stack_literals": live["arm_copies"][0]["stack_literals"],
        "tail": tail_diff(bean_image, bean_start + 2 * bean_period,
                          live_image, live_start + 2 * live_period),
    }
    return {
        "audit": "POD X3 / POD X3 Live firmware container",
        "issue": 502,
        "processor_family": "ARM big-endian instructions (BE32), with a Thumb interwork pair",
        "dsp56300_disassembler_used": False,
        "images": [bean, live],
        "comparison": comparison,
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--bean", type=Path, required=True)
    parser.add_argument("--live", type=Path, required=True)
    parser.add_argument("--check", type=Path)
    args = parser.parse_args()
    try:
        result = inventory(args.bean.read_bytes(), args.live.read_bytes())
        if args.check is None:
            print(json.dumps(result, indent=2))
        elif result != json.loads(args.check.read_text()):
            raise ValueError(f"inventory differs from {args.check}")
        else:
            print("PASS: POD X3 container index")
    except (OSError, ValueError, struct.error, zlib.error) as error:
        parser.exit(1, f"{parser.prog}: {error}\n")


if __name__ == "__main__":
    main()
