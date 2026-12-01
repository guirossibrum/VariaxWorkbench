"""Pin the POD X3 FX2-image search and the SRAM copy sites.

Reads the two archives and checks research/x3-fx2.json. Does not write
image bytes and does not execute firmware.
"""

import argparse
import hashlib
import json
import struct
import sys
from pathlib import Path

from map_x3_container import BEAN_SHA256, LIVE_SHA256, parse_archive
from map_x3_soc import (
    VA_BASE,
    be_word,
    exec_half,
    high_end,
    thumb_calls,
    va_of,
)

HEADER = 0x24
SCATTER = 0x80040088
SCATTER_HALFWORDS = {
    0x80040088: 0xB570,
    0x80040094: 0xE005,
    0x80040096: 0x0001,
    0x80040098: 0x6830,
    0x800400A2: 0x42A5,
    0x800400AE: 0xD1F2,
    0x800400B0: 0x6830,
    0x800400B2: 0x2100,
}
LIVE_BL = {0x8004009A: 0xF012, 0x8004009C: 0xFB27, 0x800400B4: 0xF012, 0x800400B6: 0xFB28}
BEAN_BL = {0x8004009A: 0xF00F, 0x8004009C: 0xFF7B, 0x800400B4: 0xF00F, 0x800400B6: 0xFF7C}
MEMCPY_BODY = (0xB410, 0x0003, 0x2A00, 0xD005, 0x780C, 0x1C49, 0x701C, 0x1C5B)
COPY_HALFWORDS = {
    0x80049C6A: 0x223C,
    0x80049C6C: 0x491E,
    0x80049C6E: 0x481F,
    0x80051F46: 0x4C25,
    0x80051F4C: 0x4F22,
    0x80051F56: 0xD11A,
    0x80051F5A: 0x220F,
    0x80051F5C: 0x0039,
    0x80051F5E: 0x0020,
    0x80051F60: 0x3042,
    0x80051F66: 0x2204,
    0x80051F68: 0x0021,
    0x80051F6A: 0x3168,
    0x80051F6C: 0x0020,
    0x80051F6E: 0x3054,
}
HANDLER_WORDS = (
    0x40009B08,
    0x40009B2C,
    0x40009B90,
    0x40009BD8,
    0x4000CC74,
    0x4000A4AC,
    0x4000A4AD,
    0x40000498,
    0x4000052C,
    0x4000062C,
)
PIDS = (0x414A, 0x414B, 0x414C)


def block_0d(image):
    offset = 0x18
    while offset + HEADER <= len(image):
        count = struct.unpack_from(">I", image, offset + 0x10)[0]
        payload = offset + HEADER
        if struct.unpack_from(">I", image, offset)[0] == 0x0D:
            return image[payload:payload + count * 4]
        offset = payload + count * 4
    raise ValueError("block 0x0d not found")


def word_reverse(blob):
    out = bytearray()
    for index in range(0, len(blob) - 3, 4):
        out += blob[index:index + 4][::-1]
    return bytes(out)


def half_swap(blob):
    out = bytearray()
    for index in range(0, len(blob) - 3, 4):
        a, b, c, d = blob[index:index + 4]
        out += bytes((c, d, a, b))
    return bytes(out)


def count_bytes(blob, needle):
    count = 0
    start = 0
    while True:
        found = blob.find(needle, start)
        if found < 0:
            return count
        count += 1
        start = found + 1


def vid_pid_pairs(blob):
    count = 0
    for pid in PIDS:
        for vid in (bytes((0x41, 0x0E)), bytes((0x0E, 0x41))):
            pid_bytes = pid.to_bytes(2, "little" if vid[0] == 0x41 else "big")
            count += count_bytes(blob, vid + pid_bytes)
    return count


def aligned_count(image, value):
    needle = struct.pack(">I", value)
    count = 0
    start = 0
    while True:
        found = image.find(needle, start)
        if found < 0:
            return count
        if found % 4 == 0:
            count += 1
        start = found + 1


def sram_base_sites(image, end_va):
    count = 0
    va = VA_BASE
    while va + 4 <= end_va:
        half = exec_half(image, va)
        if (half & 0xF800) == 0x2000 and (half & 0xFF) == 0x40:
            register = (half >> 8) & 7
            shift = exec_half(image, va + 2)
            if (
                (shift & 0xF800) == 0
                and ((shift >> 6) & 0x1F) == 24
                and ((shift >> 3) & 7) == register
                and (shift & 7) == register
            ):
                count += 1
        va += 2
    return count


def scatter_records(image, table, limit):
    records = []
    va = table
    while va < limit:
        records.append({
            "at": f"0x{va:08x}",
            "word0": f"0x{be_word(image, va):08x}",
            "word1": f"0x{be_word(image, va + 4):08x}",
            "word2": f"0x{be_word(image, va + 8):08x}",
        })
        va += 12
    return records


def catalog(bean, live):
    bean_tail = block_0d(bean)
    live_tail = block_0d(live)
    if bean_tail[:4] != b"L6TD" or live_tail[:4] != b"L6TD":
        raise ValueError("block 0x0d does not start with L6TD")
    differing = sum(left != right for left, right in zip(bean_tail, live_tail))
    cpucs = 0
    pairs = 0
    for payload in (bean_tail, live_tail):
        for view in (payload, word_reverse(payload), half_swap(payload)):
            cpucs += count_bytes(view, bytes((0x90, 0xE6, 0x00)))
            pairs += vid_pid_pairs(view)
        swapped = word_reverse(payload)
        for label in (b"VARIAX", b"TONE 1", b"MIDI CH"):
            if label not in swapped:
                raise ValueError(f"L6TD is missing {label!r}")
    for image in (bean, live):
        for va, half in SCATTER_HALFWORDS.items():
            if exec_half(image, va) != half:
                raise ValueError(f"scatter halfword at {va:#x} differs")
    for va, half in {**LIVE_BL, **COPY_HALFWORDS}.items():
        if exec_half(live, va) != half:
            raise ValueError(f"live halfword at {va:#x} differs")
    for va, half in BEAN_BL.items():
        if exec_half(bean, va) != half:
            raise ValueError(f"bean halfword at {va:#x} differs")
    for image, memcpy in ((live, 0x800526EC), (bean, 0x8004FF94)):
        body = tuple(exec_half(image, memcpy + 2 * index) for index in range(8))
        if body != MEMCPY_BODY:
            raise ValueError(f"memcpy body at {memcpy:#x} differs")
    live_end = va_of(high_end(live))
    bean_end = va_of(high_end(bean))
    live_calls = [site for site, dest in thumb_calls(live, live_end) if dest == SCATTER]
    bean_calls = [site for site, dest in thumb_calls(bean, bean_end) if dest == SCATTER]
    if live_calls or bean_calls:
        raise ValueError(f"scatter has flash calls {live_calls} {bean_calls}")
    live_table = be_word(live, 0x800400C4)
    live_limit = be_word(live, 0x800400C8)
    bean_table = be_word(bean, 0x800400C4)
    bean_limit = be_word(bean, 0x800400C8)
    if (live_table, live_limit) != (0x80053C50, 0x80053C74):
        raise ValueError("live scatter pool moved")
    if (bean_table, bean_limit) != (0x800514F8, 0x8005151C):
        raise ValueError("bean scatter pool moved")
    if be_word(live, 0x80049CEC) != 0x40000004 or be_word(live, 0x80049CE8) != 0x80040014:
        raise ValueError("vector copy pools moved")
    if be_word(live, 0x80051FDC) != 0x40007704 or be_word(live, 0x80051FD8) != 0x8006F8B8:
        raise ValueError("15-byte copy pools moved")
    return {
        "audit": "POD X3 FX2 image search and SRAM copies",
        "issue": 502,
        "block_0x0d": {
            "magic": "L6TD",
            "payload_bytes": len(live_tail),
            "bean_sha256": hashlib.sha256(bean_tail).hexdigest(),
            "live_sha256": hashlib.sha256(live_tail).hexdigest(),
            "differing_bytes": differing,
            "cpucs_mov_dptr_all_views": cpucs,
            "vid_pid_pairs_all_views": pairs,
        },
        "scatter_walker": {
            "thumb_va": "0x80040088",
            "flash_bl_sites": [],
            "address_literals": {
                "0x80040088": aligned_count(live, 0x80040088) + aligned_count(bean, 0x80040088),
                "0x80040089": aligned_count(live, 0x80040089) + aligned_count(bean, 0x80040089),
            },
            "live_table": "0x80053c50",
            "live_limit": "0x80053c74",
            "live_records": scatter_records(live, live_table, live_limit),
            "bean_table": "0x800514f8",
            "bean_limit": "0x8005151c",
            "bean_records": scatter_records(bean, bean_table, bean_limit),
        },
        "resolved_copies": [
            {
                "site": "0x80049c70",
                "dest": "0x40000004",
                "source": "0x80040014",
                "length": 0x3C,
            },
            {
                "site": "0x80051f62",
                "dest": "0x40007746",
                "source": "0x8006f8b8",
                "length": 0x0F,
                "skipped_when_prior_call_returns_nonzero": True,
            },
            {
                "site": "0x80051f70",
                "dest": "0x40007758",
                "source": "0x4000776c",
                "length": 4,
                "skipped_when_prior_call_returns_nonzero": True,
            },
        ],
        "live_aligned_handler_words": {
            f"0x{value:08x}": aligned_count(live, value) for value in HANDLER_WORDS
        },
        "thumb_sram_base_constructions": sram_base_sites(live, live_end),
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--bean", type=Path, required=True)
    parser.add_argument("--live", type=Path, required=True)
    parser.add_argument("--check", type=Path)
    args = parser.parse_args()
    try:
        _bean_record, bean = parse_archive(args.bean.read_bytes(), BEAN_SHA256)
        _live_record, live = parse_archive(args.live.read_bytes(), LIVE_SHA256)
        result = catalog(bean, live)
        if args.check is None:
            print(json.dumps(result, indent=2))
        elif result != json.loads(args.check.read_text()):
            raise ValueError(f"FX2 search differs from {args.check}")
        else:
            print("PASS: POD X3 FX2 image search")
    except (OSError, ValueError, struct.error, json.JSONDecodeError) as error:
        parser.exit(1, f"{parser.prog}: {error}\n")


if __name__ == "__main__":
    main()
