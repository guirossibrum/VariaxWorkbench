"""Pin the POD X3 bean 1.21 archive and its opcode table.

The bean 2.00 and Live 2.01 checks have separate JSON files. This script
reads those archives plus bean 1.21 and checks research/x3-121.json. It does not write
image bytes and it does not execute firmware.
"""

import argparse
import hashlib
import json
import struct
import sys
from pathlib import Path

from map_x3_banks import blocks, per_tone_word_sum_offset, word, word_sum
from map_x3_container import BEAN_SHA256, LIVE_SHA256, VECTOR_RUN, parse_archive
from map_x3_models import model_records
from map_x3_soc import be_word, exec_half

SHA121 = "73be4a8d8889a535b8fb4177e3b2e8dacb88d3b472b43735bac21873102579b0"
VERSION121 = 0x01210000
TABLE_OFFSETS = (
    0x004E, 0x0282, 0x0096, 0x0282, 0x00E4, 0x0282, 0x0282, 0x0282,
    0x0282, 0x0282, 0x0282, 0x0282, 0x0282, 0x0282, 0x0282, 0x0282,
    0x0126, 0x0152, 0x015A, 0x01AE, 0x0200, 0x024E, 0x0256, 0x0282,
    0x0282, 0x0282, 0x0282, 0x0282, 0x0282, 0x0282, 0x0282, 0x0282,
    0x025E, 0x0266, 0x0282, 0x0282, 0x0282, 0x0282, 0x0282, 0x0270,
)
ADD_PC = {"bean_2_00": 0x80048C8A, "live_2_01": 0x80048F02, "bean_1_21": 0x800487AA}
SLOT_PTR = {"bean_2_00": 0x400077D9, "live_2_01": 0x40007999, "bean_1_21": 0x400077D9}
EXIT_OFFSET = 0x0282
ACTIVE = {
    0x00: "stored or current read",
    0x02: "both tones",
    0x04: "one tone",
    0x10: "unnamed",
    0x11: "unnamed",
    0x12: "two values",
    0x13: "boolean parameter",
    0x14: "parameter sentinel",
    0x15: "parameter full",
    0x16: "parameter table",
    0x20: "session command",
    0x21: "session query",
    0x27: "slot select",
}
ADDED_IN_200 = (
    ("Delay", "0x02020029", "Dynamic Dly"),
    ("Filter", "0x020a0023", "Frequency Shifter"),
    ("Filter", "0x020a0024", "Q Filter"),
    ("Filter", "0x020a0025", "V Tron"),
    ("Mod", "0x0203004e", "Pitch Vibrato"),
    ("Mod", "0x0203004f", "Barberpole Phaser"),
    ("Mod", "0x02030050", "Dimension"),
    ("Mod", "0x02030051", "Pattern Tremolo"),
    ("Mod", "0x02030052", "Script Phase"),
    ("Mod", "0x02030053", "Voice Box"),
    ("Mod", "0x02030054", "Octisynth"),
    ("Mod", "0x02030055", "Vocoder"),
)
HANDLERS = (
    0x40009B08, 0x40009B2C, 0x40009B90, 0x40009BD8, 0x4000CC74, 0x4000A4AC, 0x4000A4AD,
)
REPLY = (0x785C, 0x2501, 0x70DD, 0x2540, 0x705D, 0x2300, 0x43DB, 0x4299, 0xD101)
COPY_BOTH = (0x2280, 0x0152, 0x1F12, 0x58A1, 0x5081, 0xD1FB)
COPY_ONE = (0x02F9, 0x1841, 0x2380, 0x011B, 0x1F1B, 0x58E2, 0x50CA, 0xD1FB)
TONE_INDEX = (0x2F00, 0xD001, 0x2F01, 0xD111)
SLOT = (0x6820, 0x4906, 0x2202, 0x700A, 0x3630, 0x6030, 0x60F5)
PROLOGUE = ((-12, 0x2927), (-10, 0xD900), (-6, 0xA301), (-4, 0x0049), (-2, 0x5A5B), (0, 0x449F))
# Bit 9 of the Thumb add/sub immediate selects the operation: 0 is ADD.
# 0x1D04 is adds r4, r0, #4. 0x1F12 and 0x1F1B are subs rd, rd, #4.
LITERAL_LOADS = (
    (-0x3A, 0xB5F0), (-0x38, 0xB084), (-0x32, 0x2800), (-0x30, 0xD100),
    (-0x24, 0x1D04), (-0x22, 0x48AD), (-0x20, 0x2180), (-0x1E, 0x0109),
    (-0x1C, 0x1841), (-0x14, 0x4EAC), (-0x12, 0x2500), (-0x0E, 0x78C9),
)
BOTH_TEST = (0x6827, 0x1D24, 0x2100, 0x43C9, 0x428F, 0xD10E)
ONE_LOAD = (0x6827, 0x1D24)
SEND_FIRST = (0x2101, 0xA802)
SEND_NEXT = (0x0129, 0x9801)
# cmp r0, #0; beq; movs r2, #0; b; movs r2, #0; mvns r2, r2.
# A zero return selects 0xFFFFFFFF. A nonzero return leaves 0.
STATUS_WORD = (0x2800, 0xD001, 0x2200, 0xE001, 0x2200, 0x43D2)
STATUS_DELTA = 0xCE
# ldr r0, [pc]; strb r1, [r0]; b. Command id 3 stores the value byte.
CMD3 = (0x4843, 0x7001, 0xE01D)
CMD3_DELTA = -0x152
CMD3_POOL = 0x40000043
# movs r2, #0x22; strb [r1, #3]; movs r2, #0x40; strb [r1, #1]; movs r1, #4.
QUERY_REPLY = (0x2222, 0x70CA, 0x2240, 0x704A, 0x2104)
QUERY_DELTA = -0x84
# Eight command-id bytes, stored little-endian in these halfwords.
CMD_TABLE = (0x5406, 0x1654, 0x221C, 0x3C32)
CMD_TABLE_DELTA = -0x16A
REPLY03 = (
    0xB505, 0x4669, 0x7848, 0x2203, 0x70CA, 0x2240, 0x704A, 0x2102,
    0xF7FF, 0xFFEE, 0x2101, 0x4668,
)
REPLY03_NEXT = (0x2101, 0xA801)
REPLY03_AT = {"bean_2_00": 0x8004833C, "live_2_01": 0x800485B4, "bean_1_21": 0x80047E5C}
SLOT_FN = (
    0xB570, 0xB082, 0x0004, 0x0015, 0x2600, 0xA801, 0xF000, 0xF842,
    0x2800, 0xD015, 0x4668, 0x7901, 0xF000, 0xF830, 0x2800, 0xD00F,
    0x9800, 0x6880, 0x2800, 0xD00B, 0x042A, 0x0C12, 0x0021, 0x9800,
)
SLOT_FN_AT = {"bean_2_00": 0x8004A4C0, "live_2_01": 0x8004A728, "bean_1_21": 0x80049FE0}
# movs r1, #0x80; lsls r1, r1, #24; cmp r0, r1; blo.
RANGE_CMP = (0x2180, 0x0609, 0x4288, 0xD31E)
RANGE_AT = {"bean_2_00": 0x8004A20E, "live_2_01": 0x8004A476, "bean_1_21": 0x80049D2E}
SETUP_AT = {"bean_2_00": 0x8004FF48, "live_2_01": 0x800526A0, "bean_1_21": 0x8004F9F4}
SETUP_POOL = {"bean_2_00": 0x4000A0BD, "live_2_01": 0x4000A339, "bean_1_21": 0x4000A0C1}
# mov r1, sp; three byte stores; movs r0, #0x11; strb [r1, #3]; movs r1, #4.
UNNAMED_11 = (0x4669, 0x7008, 0x2240, 0x704A, 0x7088, 0x2011, 0x70C8, 0x2104)
UNNAMED_11_DELTA = 0x47C
FLAG_STORE = (0x3623, 0x2001, 0x7030)
BX_POOL = (0x4B00, 0x4718)
GATE_HEAD = (0x4801, 0x6800, 0x4770, 0x46C0)
BASE_PTR = {"bean_2_00": 0x400010C8, "live_2_01": 0x400011A0, "bean_1_21": 0x400010C8}
R6_PTR = {"bean_2_00": 0x40006AC4, "live_2_01": 0x40006C0C, "bean_1_21": 0x40006AC4}
TRAMPOLINES = {
    "bean_2_00": {
        "message": 0x8004F580, "message_sram": 0x40008B35,
        "gate": 0x8004F658, "gate_sram": 0x40007544,
        "send": 0x8004FF40, "send_sram": 0x4000A181,
    },
    "live_2_01": {
        "message": 0x80051CD8, "message_sram": 0x40008D35,
        "gate": 0x80051DB0, "gate_sram": 0x40007700,
        "send": 0x80052698, "send_sram": 0x4000A3FD,
    },
    "bean_1_21": {
        "message": 0x8004F0A0, "message_sram": 0x40008B35,
        "gate": 0x8004F178, "gate_sram": 0x40007544,
        "send": 0x8004F9EC, "send_sram": 0x4000A185,
    },
}


def runs(image):
    found = []
    cursor = 0
    while True:
        offset = image.find(VECTOR_RUN, cursor)
        if offset < 0:
            return found
        if offset % 4 == 0 and image[offset + 20:offset + 24] == b"\x00" * 4:
            found.append(offset)
        cursor = offset + 4


def half(image, va):
    return exec_half(image, va)


def require_halfwords(image, origin, expected, label):
    for index, item in enumerate(expected):
        found = half(image, origin + 2 * index)
        if found != item:
            raise ValueError(f"{label} at {origin + 2 * index:#x} is {found:#x}, expected {item:#x}")


def aligned_count(blob, value):
    needle = struct.pack(">I", value)
    count = 0
    cursor = 0
    while True:
        found = blob.find(needle, cursor)
        if found < 0:
            return count
        if found % 4 == 0:
            count += 1
        cursor = found + 1


def views(blob):
    size = len(blob) - (len(blob) % 4)
    word_rev = bytearray(size)
    half_swap = bytearray(size)
    for offset in range(0, size, 4):
        word_rev[offset:offset + 4] = blob[offset:offset + 4][::-1]
        half_swap[offset:offset + 4] = blob[offset + 2:offset + 4] + blob[offset:offset + 2]
    return (blob, bytes(word_rev), bytes(half_swap))


def vid_pid(blob):
    count = 0
    for vid in (b"\x41\x0e", b"\x0e\x41", b"\x04\xb4", b"\xb4\x04"):
        for pid in (b"\x4a\x41", b"\x41\x4a", b"\x4b\x41", b"\x41\x4b", b"\x4c\x41", b"\x41\x4c"):
            count += blob.count(vid + pid)
    return count


def descriptor_pairs(blob):
    count = 0
    cursor = 0
    while True:
        found = blob.find(b"\x12\x01", cursor)
        if found < 0:
            return count
        window = blob[found:found + 20]
        if any(token in window for token in (b"\x41\x0e", b"\x0e\x41", b"\x04\xb4", b"\xb4\x04")):
            count += 1
        cursor = found + 1


def dptr_window(blob):
    cpucs = []
    other = []
    cursor = 0
    while True:
        found = blob.find(b"\x90", cursor)
        if found < 0 or found + 3 > len(blob):
            return cpucs, other
        address = (blob[found + 1] << 8) | blob[found + 2]
        if address == 0xE600:
            cpucs.append(found)
        elif 0xE400 <= address <= 0xE7FF:
            other.append(found)
        cursor = found + 1


def table_offsets(image, add_pc):
    return tuple(half(image, add_pc + 2 + 2 * index) for index in range(len(TABLE_OFFSETS)))


def bl_target(image, va):
    first = half(image, va)
    second = half(image, va + 2)
    if not (0xF000 <= first <= 0xF7FF and 0xF800 <= second <= 0xFFFF):
        raise ValueError(f"expected a Thumb BL at {va:#x}")
    offset = ((first & 0x7FF) << 12) | ((second & 0x7FF) << 1)
    if first & 0x0400:
        offset -= 1 << 23
    return va + 4 + offset


def families(records):
    counts = {}
    for record in records:
        counts[record["kind"]] = counts.get(record["kind"], 0) + 1
    return counts


def catalog(blob121, archive121, bean_blob, live_blob):
    meta, image = parse_archive(blob121, SHA121)
    if meta["product_id"] != "0x000c0000" or meta["version_word"] != "0x01210000":
        raise ValueError("1.21 HEAD product or version moved")
    if meta["archive_bytes"] != 587644 or meta["image_bytes"] != 3183684:
        raise ValueError("1.21 size moved")
    if image[0x40:0x44] != b"0121":
        raise ValueError("1.21 ASCII version moved")
    counted = word(image, 0x44)
    if word_sum(image, 0x4C, counted) != word(image, 0x48):
        raise ValueError("1.21 L6IA word at 0x48 is not the word sum")
    vectors = runs(image)
    if vectors != [0x4C, 0x2CC58]:
        raise ValueError("1.21 vector runs moved")
    if be_word(image, 0x80040020) != 0x80040048 or be_word(image, 0x8006CC2C) != 0x80004048:
        raise ValueError("1.21 reset literal moved")
    if (be_word(image, 0x80040078), be_word(image, 0x8004007C)) != (0x40007CE0, 0x40007AE0):
        raise ValueError("1.21 stack literals moved")

    bean_meta, bean = parse_archive(bean_blob, BEAN_SHA256)
    live_meta, live = parse_archive(live_blob, LIVE_SHA256)
    bean_blocks = blocks(bean, 0x02000000)
    live_blocks = blocks(live, 0x02010000)
    found = blocks(image, VERSION121)
    if [item["id"] for item in found] != [item["id"] for item in bean_blocks]:
        raise ValueError("1.21 block ids differ from bean 2.00")
    if per_tone_word_sum_offset(image, found) is not None:
        raise ValueError("1.21 grew a per-tone word-sum field")
    block_rows = []
    for old, row in zip(bean_blocks, found):
        same = old["payload_sha256"] == row["payload_sha256"]
        if row["id"] not in {"0x0", "0x1", "0xd"} and not same:
            raise ValueError(f"preset block {row['id']} no longer matches bean 2.00")
        if row["id"] in {"0x0", "0x1", "0xd"} and same:
            raise ValueError(f"block {row['id']} unexpectedly matches bean 2.00")
        block_rows.append({
            "id": row["id"],
            "file_offset": row["file_offset"],
            "word_count": row["word_count"],
            "checksum": row["checksum"],
            "tone_records": row["tone_records"],
            "payload_sha256": row["payload_sha256"],
            "payload_matches_bean_2_00": same,
        })
    tail = next(row for row in found if row["id"] == "0xd")
    tail_at = int(tail["file_offset"], 16) + 0x24
    if image[tail_at:tail_at + 4] != b"L6TD":
        raise ValueError("1.21 block 0x0d does not start with L6TD")

    old_models = {(item["kind"], item["id_be"], item["name"]) for item in model_records(bean)}
    new_models = model_records(image)
    new_set = {(item["kind"], item["id_be"], item["name"]) for item in new_models}
    if len(new_models) != 206 or old_models - new_set != set(ADDED_IN_200) or new_set - old_models:
        raise ValueError("1.21 model-name difference moved")

    images = {"bean_2_00": bean, "live_2_01": live, "bean_1_21": image}
    for label, add_pc in ADD_PC.items():
        if table_offsets(images[label], add_pc) != TABLE_OFFSETS:
            raise ValueError(f"{label} opcode-table offsets moved")
        for delta, expected in PROLOGUE:
            if half(images[label], add_pc + delta) != expected:
                raise ValueError(f"{label} prologue at {add_pc + delta:#x} moved")
        require_halfwords(images[label], add_pc + 0x5A, REPLY, label + " reply")
        require_halfwords(images[label], add_pc + 0xA6, COPY_BOTH, label + " both-tone copy")
        require_halfwords(images[label], add_pc + 0xF4, COPY_ONE, label + " one-tone copy")
        require_halfwords(images[label], add_pc + 0xEC, TONE_INDEX, label + " tone index")
        require_halfwords(images[label], add_pc + 0x274, SLOT, label + " slot")
        if be_word(images[label], add_pc + 0x292) != SLOT_PTR[label]:
            raise ValueError(f"{label} slot pointer moved")
        for delta, expected in LITERAL_LOADS:
            if half(images[label], add_pc + delta) != expected:
                raise ValueError(f"{label} literal load at {add_pc + delta:#x} moved")
        if be_word(images[label], add_pc + 0x296) != BASE_PTR[label]:
            raise ValueError(f"{label} tone base moved")
        if be_word(images[label], add_pc + 0x29E) != R6_PTR[label]:
            raise ValueError(f"{label} r6 literal moved")
        require_halfwords(images[label], add_pc + 0x88, SEND_FIRST, label + " first send")
        require_halfwords(images[label], add_pc + 0x90, SEND_NEXT, label + " second send")
        require_halfwords(images[label], add_pc + 0x9A, BOTH_TEST, label + " both-tone test")
        require_halfwords(images[label], add_pc + 0xE8, ONE_LOAD, label + " one-tone load")
        require_halfwords(images[label], add_pc + 0xBC, FLAG_STORE, label + " both-tone flag")
        require_halfwords(images[label], add_pc + 0x10E, FLAG_STORE, label + " one-tone flag")
        require_halfwords(images[label], add_pc + STATUS_DELTA, STATUS_WORD, label + " status word")
        require_halfwords(images[label], add_pc + CMD3_DELTA, CMD3, label + " command 3")
        cmd3_ldr = add_pc + CMD3_DELTA
        cmd3_pool = ((cmd3_ldr + 4) & ~3) + (CMD3[0] & 0xFF) * 4
        if be_word(images[label], cmd3_pool) != CMD3_POOL:
            raise ValueError(f"{label} command 3 pool moved")
        require_halfwords(images[label], add_pc + QUERY_DELTA, QUERY_REPLY, label + " query reply")
        require_halfwords(images[label], add_pc + CMD_TABLE_DELTA, CMD_TABLE, label + " command table")
        require_halfwords(images[label], add_pc + UNNAMED_11_DELTA, UNNAMED_11, label + " index 0x11 reply")
        reply03 = REPLY03_AT[label]
        require_halfwords(images[label], reply03, REPLY03, label + " reply 0x03")
        require_halfwords(images[label], reply03 + 28, REPLY03_NEXT, label + " reply 0x03 tail")
        require_halfwords(images[label], SLOT_FN_AT[label], SLOT_FN, label + " slot function")
        require_halfwords(images[label], RANGE_AT[label], RANGE_CMP, label + " range compare")
        require_halfwords(images[label], SETUP_AT[label], BX_POOL, label + " setup bx")
        if be_word(images[label], SETUP_AT[label] + 4) != SETUP_POOL[label]:
            raise ValueError(f"{label} setup pool moved")
        sites = TRAMPOLINES[label]
        if bl_target(images[label], reply03 + 24) != sites["send"]:
            raise ValueError(f"{label} reply 0x03 first send moved")
        if bl_target(images[label], reply03 + 32) != sites["send"]:
            raise ValueError(f"{label} reply 0x03 second send moved")
        calls = {
            "message": bl_target(images[label], add_pc - 0x2C),
            "gate": bl_target(images[label], add_pc - 0x36),
            "send_a": bl_target(images[label], add_pc + 0x8C),
            "send_b": bl_target(images[label], add_pc + 0x94),
        }
        if calls["message"] != sites["message"] or calls["gate"] != sites["gate"]:
            raise ValueError(f"{label} prologue trampoline moved: {calls}")
        if calls["send_a"] != sites["send"] or calls["send_b"] != sites["send"]:
            raise ValueError(f"{label} send trampoline moved: {calls}")
        require_halfwords(images[label], sites["message"], BX_POOL, label + " message bx")
        require_halfwords(images[label], sites["send"], BX_POOL, label + " send bx")
        require_halfwords(images[label], sites["gate"], GATE_HEAD, label + " gate")
        if be_word(images[label], sites["message"] + 4) != sites["message_sram"]:
            raise ValueError(f"{label} message pool moved")
        if be_word(images[label], sites["send"] + 4) != sites["send_sram"]:
            raise ValueError(f"{label} send pool moved")
        if be_word(images[label], sites["gate"] + 8) != sites["gate_sram"]:
            raise ValueError(f"{label} gate pool moved")
    for value in HANDLERS:
        if aligned_count(image, value) or aligned_count(archive121, value):
            raise ValueError(f"1.21 contains live SRAM address {value:#x}")
    if aligned_count(image, 0x40009908) != 2:
        raise ValueError("1.21 default-handler literal count moved")

    cpucs = []
    pairs = descriptors = eeprom = 0
    for view in views(image) + views(archive121):
        cpu, _other = dptr_window(view)
        cpucs.extend(cpu)
        pairs += vid_pid(view)
        descriptors += descriptor_pairs(view)
        eeprom += view.count(b"\xC2\x41\x0E") + view.count(b"\xC0\x41\x0E")
    _cpu, raw_window = dptr_window(image)
    if cpucs:
        raise ValueError(f"1.21 MOV DPTR,#0xE600 count is {len(cpucs)}")
    if pairs or descriptors or eeprom:
        raise ValueError(
            f"1.21 descriptor marks moved: pairs={pairs} descriptors={descriptors} eeprom={eeprom}"
        )
    if raw_window != [0x2D5FD9, 0x2E3A81, 0x2E9079]:
        raise ValueError(
            "1.21 raw MOV DPTR E4-E7 offsets moved: " + " ".join(f"{item:#x}" for item in raw_window)
        )
    for offset in raw_window:
        if image[offset:offset + 3] == b"\x90\xe6\x00":
            raise ValueError("1.21 raw image contains MOV DPTR,#0xE600")

    return {
        "audit": "POD X3 bean 1.21 index and opcode table",
        "issue": 502,
        "claim": "static where a byte or halfword is named; the host opcode names are the #509 catalog",
        "archive": {
            "sha256": SHA121,
            "bytes": meta["archive_bytes"],
            "product_id": meta["product_id"],
            "version_word": meta["version_word"],
            "head_md5": meta["head_md5"],
            "image_bytes": meta["image_bytes"],
            "image_sha256": meta["image_sha256"],
            "ascii_version": "0121",
            "vector_file_offsets": ["0x4c", "0x2cc58"],
            "reset_literals": ["0x80040048", "0x80004048"],
            "stack_literals": ["0x40007ce0", "0x40007ae0"],
            "l6ia_word_0x48_matches_be_word_sum": True,
            "per_tone_word_sum_field_offset": None,
        },
        "blocks": block_rows,
        "models": {
            "count": 206,
            "bean_2_00_count": 218,
            "kind_counts": families(new_models),
            "names_added_in_bean_2_00": [
                {"kind": kind, "id_be": ident, "name": name} for kind, ident, name in ADDED_IN_200
            ],
        },
        "opcode_table": {
            "add_pc": {label: f"0x{value:08x}" for label, value in ADD_PC.items()},
            "index": "byte 3 of the first word loaded from the pointer returned by the message trampoline",
            "limit_halfword": "0x2927",
            "limit_immediate": "0x27",
            "entry_count": 40,
            "offsets": [f"0x{item:04x}" for item in TABLE_OFFSETS],
            "exit_offset": f"0x{EXIT_OFFSET:04x}",
            "active_indexes": {f"0x{index:02x}": name for index, name in ACTIVE.items()},
            "reply_stores": {"byte_1": "0x40", "byte_3": "0x01"},
            "both_tone_copy_bytes": "0x1000",
            "one_tone_copy_bytes": "0x800",
            "edit_buffer_word": "0xffffffff",
            "tone_index_immediates": [0, 1],
            "slot_byte_address": "0x400077d9",
            "live_slot_byte_address": "0x40007999",
            "slot_byte_value": 2,
            "dispatcher_push": {label: f"0x{value - 0x3a:08x}" for label, value in ADD_PC.items()},
            "tone_sram_base": {label: f"0x{value:08x}" for label, value in BASE_PTR.items()},
            "r6_literal": {label: f"0x{value:08x}" for label, value in R6_PTR.items()},
            "flag_byte": {label: f"0x{value + 0x23:08x}" for label, value in R6_PTR.items()},
            "slot_word_address": {label: f"0x{value + 0x30:08x}" for label, value in R6_PTR.items()},
            "trampolines": {
                label: {key: f"0x{value:08x}" for key, value in sites.items()}
                for label, sites in TRAMPOLINES.items()
            },
            "status_word_on_zero_return": "0xffffffff",
            "status_word_on_nonzero_return": "0x0",
            "reply_03": {
                "byte_1": "0x40",
                "byte_3": "0x03",
                "entry": {label: f"0x{value:08x}" for label, value in REPLY03_AT.items()},
            },
            "reply_22_byte_3": "0x22",
            "command_3_byte_address": "0x40000043",
            "slot_function": {label: f"0x{value:08x}" for label, value in SLOT_FN_AT.items()},
            "range_compare_immediate": "0x80000000",
            "setup_trampoline": {
                label: {
                    "flash": f"0x{SETUP_AT[label]:08x}",
                    "sram": f"0x{SETUP_POOL[label]:08x}",
                }
                for label in SETUP_AT
            },
        },
        "fx2_and_sram": {
            "mov_dptr_cpucs_all_views": 0,
            "vid_pid_pairs_all_views": 0,
            "descriptor_vid_windows": 0,
            "eeprom_boot_marks": 0,
            "raw_image_dptr_e4_e7_offsets": ["0x2d5fd9", "0x2e3a81", "0x2e9079"],
            "live_handler_addresses_in_1_21": 0,
            "default_handler_literal": "0x40009908",
            "default_handler_aligned_count": 2,
        },
        "compared_archives": {
            "bean_2_00_sha256": bean_meta["archive_sha256"],
            "live_2_01_sha256": live_meta["archive_sha256"],
        },
    }


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--bean121", type=Path, required=True)
    parser.add_argument("--bean", type=Path, required=True)
    parser.add_argument("--live", type=Path, required=True)
    parser.add_argument("--check", type=Path)
    args = parser.parse_args(argv)
    try:
        result = catalog(
            args.bean121.read_bytes(),
            args.bean121.read_bytes(),
            args.bean.read_bytes(),
            args.live.read_bytes(),
        )
        if args.check is None:
            print(json.dumps(result, indent=2))
        elif result != json.loads(args.check.read_text()):
            raise ValueError(f"catalog differs from {args.check}")
        else:
            print("PASS: POD X3 bean 1.21 index")
    except (OSError, ValueError, struct.error, json.JSONDecodeError) as error:
        parser.exit(1, f"{parser.prog}: {error}\n")


if __name__ == "__main__":
    sys.exit(main())
