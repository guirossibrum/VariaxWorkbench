"""Pin the POD X3 live image's LPC-shaped literal pools and the IRQ exits.

The live high copy is linked at 0x80040000. Each big-endian word stores the
Thumb instruction for the lower address in its low halfword. This script
checks that packing, the init literal pool, the VIC slot calls, the absence
of on-chip USB addresses, and the external-bank writer at 0x8007188C. It
does not write image bytes and it does not execute the image. --unicorn
runs only the four PLL-feed halfwords inside Unicorn.
"""

import argparse
import json
from pathlib import Path
import struct

from map_x3_container import BEAN_SHA256, LIVE_SHA256, parse_archive

FILE_VEC = 0x4C
VA_BASE = 0x80040000
ENTRY_VA = 0x800400D4
ENTRY_WORD = 0x4D054C04
PLL_FEED = {
    0x80049BD0: 0x20AA,
    0x80049BD2: 0x64E8,
    0x80049BD4: 0x2155,
    0x80049BD6: 0x64E9,
}
INIT_POOL = {
    0x80049CB4: 0xE01FC040,
    0x80049CB8: 0xFFE00000,
    0x80049CBC: 0x12001CE0,
    0x80049CC0: 0x12000800,
    0x80049CC4: 0xE002C000,
    0x80049CC8: 0x80025505,
    0x80049CCC: 0x15400403,
    0x80049CD0: 0x0FE149D4,
    0x80049CD4: 0xE01FC1A0,
    0x80049CD8: 0x3FFFC000,
    0x80049CDC: 0x01D60600,
    0x80049CE0: 0xE0028028,
    0x80049CE4: 0x01120600,
    0x80049CE8: 0x80040014,
    0x80049CEC: 0x40000004,
    0x80049CF0: 0xFFFFF00C,
    0x80049CF4: 0x40009B08,
    0x80049CF8: 0x057E3FFF,
    0x80049CFC: 0x40004CF4,
    0x80049D18: 0xE01FC0C4,
}
TRAMPOLINES = {
    0x80071864: 0x40009B2C,
    0x8007186C: 0x40009B90,
    0x80071874: 0x40009BD8,
}
BANK_POOL = {
    0x80071B0C: 0x4000062C,
    0x80071B10: 0x0000FDFF,
    0x80071B14: 0xFFFFFDFF,
    0x80071B18: 0x4000052C,
}
TIMER_HANDLER_POOL = 0x800745A8
TIMER_HANDLER = 0x4000CC74
BEAN_FEED = 0x80049980
BEAN_POOL = {
    0x80049A64: 0xE01FC040,
    0x80049A68: 0xFFE00000,
    0x80049A6C: 0x12001CE0,
    0x80049A70: 0x12000800,
    0x80049A74: 0x12001800,
    0x80049A88: 0xE01FC1A0,
    0x80049A8C: 0x3FFFC000,
    0x80049AA4: 0xFFFFF00C,
    0x80049AA8: 0x40009904,
    0x80049AAC: 0x057E3FFF,
    0x80049ACC: 0xE01FC0C4,
}
INSTALLER = 0x800717F8
EXTINT = 0x800715CC
BANK_WRITER = 0x8007188C
BANK_END = 0x80071B0A
MEMCPY = 0x800526EC
VIC_TABLE = 0x800540D0
USB_ABSENT = (
    0xFFE0C000, 0xFFE0C200, 0xFFE0C210, 0xFFE0C218, 0xFFE0C21C,
    0xE0090000, 0xE0090010, 0xE0090018,
    0x7FD00000, 0xFFE0CFF4, 0xE01FC1C0, 0xFFE08000, 0xFFE04000,
    0xE0018000, 0xE001C000,
)


def va_of(file_off):
    return VA_BASE + (file_off - FILE_VEC)


def file_of(va):
    return FILE_VEC + (va - VA_BASE)


def be_word(image, va):
    return struct.unpack_from(">I", image, file_of(va & ~3))[0]


def exec_half(image, va):
    word = be_word(image, va)
    if va & 2:
        return (word >> 16) & 0xFFFF
    return word & 0xFFFF


def high_end(image):
    """File offset of the second vector run, the high copy's exclusive end."""
    needle = struct.pack(">I", 0xE59FF018) * 5
    second = image.find(needle, FILE_VEC + 4)
    if second < 0:
        raise ValueError("second vector run not found")
    return second


def thumb_calls(image, end_va):
    found = []
    va = VA_BASE
    while va + 4 <= end_va:
        first = exec_half(image, va)
        second = exec_half(image, va + 2)
        if 0xF000 <= first <= 0xF7FF and 0xF800 <= second <= 0xFFFF:
            offset = ((first & 0x7FF) << 12) | ((second & 0x7FF) << 1)
            if first & 0x0400:
                offset -= 1 << 23
            found.append((va, va + 4 + offset))
        va += 2
    return found


def call_sites(calls, target):
    return [site for site, dest in calls if dest == target]


def bank_base_sites(image, end_va):
    """Sites that build 0x82<<24 and then store a halfword through that register."""
    sites = []
    va = VA_BASE
    while va + 4 <= end_va:
        half = exec_half(image, va)
        if (half & 0xF800) == 0x2000 and (half & 0xFF) == 0x82:
            register = (half >> 8) & 7
            shift = exec_half(image, va + 2)
            if (
                (shift & 0xF800) == 0
                and ((shift >> 6) & 0x1F) == 24
                and ((shift >> 3) & 7) == register
                and (shift & 7) == register
            ):
                stores = loads = 0
                for step in range(0, 16, 2):
                    op = exec_half(image, va + 2 + step)
                    base = (op >> 3) & 7
                    kind = op >> 11
                    if base == register and kind == 0b10000:
                        stores += 1
                    elif base == register and kind == 0b10001:
                        loads += 1
                sites.append((va, stores, loads))
        va += 2
    return sites


def bank_halfword_ops(image):
    """STRH/LDRH whose base register is r5, inside the bank writer."""
    stores = loads = 0
    va = BANK_WRITER
    while va < BANK_END:
        half = exec_half(image, va)
        kind = half >> 11
        base = (half >> 3) & 7
        if base == 5 and kind == 0b10000:
            stores += 1
        elif base == 5 and kind == 0b10001:
            loads += 1
        va += 2
    return stores, loads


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


def vic_pairs(image):
    pairs = []
    va = VIC_TABLE
    slot = 0
    while slot < 16:
        addr = be_word(image, va)
        control = be_word(image, va + 4)
        expect_addr = 0xFFFFF100 + 4 * slot
        expect_ctl = 0xFFFFF200 + 4 * slot
        if (addr, control) != (expect_addr, expect_ctl):
            break
        pairs.append((va, addr, control))
        va += 8
        slot += 1
    if len(pairs) != 16:
        raise ValueError(f"VIC slot table has {len(pairs)} pairs")
    return pairs


def catalog(live, bean):
    live_end = va_of(high_end(live))
    bean_end = va_of(high_end(bean))
    if be_word(live, ENTRY_VA) != ENTRY_WORD or be_word(bean, ENTRY_VA) != ENTRY_WORD:
        raise ValueError("entry word is not 0x4D054C04 in both images")
    for va, half in PLL_FEED.items():
        if exec_half(live, va) != half:
            raise ValueError(f"live PLL feed halfword at {va:#x} differs")
    bean_feed = [exec_half(bean, BEAN_FEED + 2 * index) for index in range(4)]
    if bean_feed != [0x20AA, 0x64E8, 0x2155, 0x64E9]:
        raise ValueError(f"bean PLL feed at {BEAN_FEED:#x} is {bean_feed}")
    for va, value in {**INIT_POOL, **TRAMPOLINES, **BANK_POOL}.items():
        if be_word(live, va) != value:
            raise ValueError(f"live pool word at {va:#x} differs")
    for va, value in BEAN_POOL.items():
        if be_word(bean, va) != value:
            raise ValueError(f"bean pool word at {va:#x} differs")
    if be_word(live, TIMER_HANDLER_POOL) != TIMER_HANDLER:
        raise ValueError("timer handler pool is not the SRAM pointer")
    if aligned_count(bean, TIMER_HANDLER) or aligned_count(bean, 0x40009B08):
        raise ValueError("bean contains a live-only SRAM handler pointer")
    calls = thumb_calls(live, live_end)
    installer = call_sites(calls, INSTALLER)
    extint = call_sites(calls, EXTINT)
    bank = call_sites(calls, BANK_WRITER)
    memcpy = call_sites(calls, MEMCPY)
    if installer != [0x80074582, 0x800746D8]:
        raise ValueError(f"installer calls {installer}")
    if extint:
        raise ValueError(f"EXTINT has flash callers {extint}")
    if exec_half(live, 0x8007457E) != 0x490A or exec_half(live, 0x80074580) != 0x2005:
        raise ValueError("timer install immediates changed")
    if exec_half(live, 0x800746D4) != 0x2100 or exec_half(live, 0x800746D6) != 0x2005:
        raise ValueError("timer disable immediates changed")
    stores, loads = bank_halfword_ops(live)
    if loads != 0 or stores < 1:
        raise ValueError(f"bank writer strh {stores} ldrh {loads}")
    constructions = bank_base_sites(live, live_end)
    if len(constructions) != 18 or any(item[1] < 1 or item[2] != 0 for item in constructions):
        raise ValueError(f"bank base constructions {constructions}")
    if exec_half(live, 0x800718B0) != 0x2582 or exec_half(live, 0x800718B2) != 0x062D:
        raise ValueError("bank base is not movs r5,#0x82; lsls r5,#24")
    if exec_half(live, 0x80071AE6) != 0x2E40:
        raise ValueError("bank writer loop bound is not cmp r6,#0x40")
    pairs = vic_pairs(live)
    absent = {}
    for value in USB_ABSENT:
        live_count = aligned_count(live, value)
        bean_count = aligned_count(bean, value)
        if live_count or bean_count:
            raise ValueError(f"{value:#x} occurs live {live_count} bean {bean_count}")
        absent[f"0x{value:08x}"] = 0
    return {
        "audit": "POD X3 LPC-shaped address map",
        "issue": 502,
        "thumb_packing": (
            "The low halfword of each big-endian word is the Thumb "
            "instruction at the lower address."
        ),
        "entry_word_0x800400d4": f"0x{ENTRY_WORD:08x}",
        "pll_feed_halfwords": {f"0x{va:08x}": f"0x{half:04x}" for va, half in PLL_FEED.items()},
        "init_function": "0x80049ba0",
        "bean_pll_feed": f"0x{BEAN_FEED:08x}",
        "bean_default_handler_pool": "0x40009904",
        "init_pools": {f"0x{va:08x}": f"0x{value:08x}" for va, value in INIT_POOL.items()},
        "sram_trampolines": {f"0x{va:08x}": f"0x{value:08x}" for va, value in TRAMPOLINES.items()},
        "bank_writer": {
            "entry": f"0x{BANK_WRITER:08x}",
            "epilogue": f"0x{BANK_END:08x}",
            "base_immediate": "0x82<<24",
            "strh_through_r5": stores,
            "ldrh_through_r5": loads,
            "loop_compare_immediate": "0x40",
            "pools": {f"0x{va:08x}": f"0x{value:08x}" for va, value in BANK_POOL.items()},
            "flash_call_sites": [f"0x{site:08x}" for site in bank],
            "base_constructions": len(constructions),
            "each_construction_has_a_following_strh": True,
            "each_construction_has_a_following_ldrh": False,
        },
        "vic_installer": {
            "entry": f"0x{INSTALLER:08x}",
            "flash_call_sites": [f"0x{site:08x}" for site in installer],
            "source_immediate": 5,
            "handler_pool": f"0x{TIMER_HANDLER_POOL:08x}",
            "handler_pointer": f"0x{TIMER_HANDLER:08x}",
        },
        "extint_flash_call_sites": [f"0x{site:08x}" for site in extint],
        "memcpy_flash_call_sites": [f"0x{site:08x}" for site in memcpy],
        "vic_slot_table": {
            "start": f"0x{pairs[0][0]:08x}",
            "pairs": 16,
            "first_vectaddr": f"0x{pairs[0][1]:08x}",
            "first_vectcntl": f"0x{pairs[0][2]:08x}",
            "last_vectaddr": f"0x{pairs[-1][1]:08x}",
            "last_vectcntl": f"0x{pairs[-1][2]:08x}",
        },
        "on_chip_usb_and_lpc23_words": absent,
        "live_high_copy_end": f"0x{live_end:08x}",
        "bean_high_copy_end": f"0x{bean_end:08x}",
    }


def run_unicorn_feed():
    from unicorn import Uc, UC_ARCH_ARM, UC_HOOK_MEM_WRITE, UC_MODE_LITTLE_ENDIAN, UC_MODE_THUMB
    from unicorn.arm_const import UC_ARM_REG_R0, UC_ARM_REG_R1, UC_ARM_REG_R5

    base = 0x1000
    code = bytes([0xAA, 0x20, 0xE8, 0x64, 0x55, 0x21, 0xE9, 0x64])
    machine = Uc(UC_ARCH_ARM, UC_MODE_THUMB | UC_MODE_LITTLE_ENDIAN)
    machine.mem_map(base, 0x1000)
    machine.mem_write(base, code)
    machine.mem_map(0xE01FC000, 0x1000)
    machine.reg_write(UC_ARM_REG_R5, 0xE01FC040)
    writes = []

    def remember(_uc, _access, address, size, value, _user):
        writes.append((address, value, size))

    machine.hook_add(UC_HOOK_MEM_WRITE, remember)
    machine.emu_start(base | 1, base + len(code))
    expected = [(0xE01FC08C, 0xAA, 4), (0xE01FC08C, 0x55, 4)]
    if writes != expected:
        raise ValueError(f"PLL feed writes {writes}")
    if machine.reg_read(UC_ARM_REG_R0) != 0xAA or machine.reg_read(UC_ARM_REG_R1) != 0x55:
        raise ValueError("PLL feed registers were not 0xAA and 0x55")
    return writes


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--bean", type=Path, required=True)
    parser.add_argument("--live", type=Path, required=True)
    parser.add_argument("--check", type=Path)
    parser.add_argument("--unicorn", action="store_true")
    args = parser.parse_args()
    try:
        _bean_record, bean = parse_archive(args.bean.read_bytes(), BEAN_SHA256)
        _live_record, live = parse_archive(args.live.read_bytes(), LIVE_SHA256)
        result = catalog(live, bean)
        if args.unicorn:
            writes = run_unicorn_feed()
            print("unicorn PLL feed " + " ".join(
                f"{address:#x}={value:#x}" for address, value, _size in writes
            ))
        if args.check is None:
            print(json.dumps(result, indent=2))
        elif result != json.loads(args.check.read_text()):
            raise ValueError(f"address map differs from {args.check}")
        else:
            print("PASS: POD X3 LPC-shaped address map")
    except (OSError, ValueError, struct.error, json.JSONDecodeError) as error:
        parser.exit(1, f"{parser.prog}: {error}\n")


if __name__ == "__main__":
    main()
