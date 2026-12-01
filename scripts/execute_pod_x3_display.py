"""Execute GearBox 3.72 display math in Unicorn and compare pow bytes.

Maps the pinned GearBox.exe and calls the original i386 code inside Unicorn.
Does not start GearBox, does not load it as a native process, and does not
use CPython or host libm as the comparison. Apple results come from the
pinned libSystem 88.3.9 i386 slice. Rust results come from the pinned
libm 0.2.16 helper (force-soft-floats).

Writes research/pod-x3-display.json with --write. With no flag, re-executes
and exits non-zero if the stored document differs. No tone payloads, firmware
bytes, or decompiled source are written.
"""

import argparse
import ctypes
import hashlib
import json
import struct
import subprocess
import sys
from collections import Counter
from pathlib import Path

SCRIPT_DIR = Path(__file__).resolve().parent
WORKTREE = SCRIPT_DIR.parent
sys.path.insert(0, str(SCRIPT_DIR))

from apple_tiger_math_oracle import AppleTigerMath  # noqa: E402

JSON_PATH = WORKTREE / "research" / "pod-x3-display.json"
GEARBOX_SHA256 = "e643d4c497dd7030b55649b644550a4394ff78440bc06cef4513e3731f297d7d"
APPLE_SHA256 = "36f2a3fbaa04d2ddc7a7ad600c083c637ff28fcae5aa86252509742b16325358"
LIBM_SHA256 = "b6d2cec3eae94f9f509c767b45932f1ada8350c4bdb85af2fcab4a3c14807981"
RUST_SO_RELATIVE = Path(".tools/rust-math-reference/target/release/libvariax_math_research.so")

POW_DISPATCH = 0x580BA0
POW_BODY = 0x580BFD
POW_STACK_ARGS = 0x580BE7
POW_SSE_JMP = 0x580BD6
POW_RETURN = 0x580BF3
DISPLAY = 0x474C10
FREQ = 0x47B9F0
FREQ_STORE = 0x47BAEA
REWRITE = 0x456D50
FILL = 0x455BB0
QUERY = 0x4415F0
MALLOC = 0x57EDB7
CLASSIFY = 0x43FAB0
OTHER_QUERY = 0x443280
STORE_TAG = 0x441250
GATE = 0x4E9FB0
FLAG_VA = 0x6AB9C0

WRAPPER, STACK, DONE, TRAPS = 0x20000000, 0x21000000, 0x22000000, 0x23000000
OUTPUT = WRAPPER + 0x1000
FSTP = WRAPPER
SCRATCH = 0x30000000
TIB = 0x24000000

# Formats named by the switch in FUN_00474c10. The 0x1000015-0x1000018 rows
# call string helpers; a fault on the first input skips the rest of that code.
FORMATS = [
    0, 1, 2, 3, 4, 5, 6, 7,
    0x1000002, 0x1000003, 0x1000004, 0x1000005, 0x1000006,
    0x1000007, 0x1000008, 0x1000009,
    0x1000015, 0x1000016, 0x1000017, 0x1000018, 0x1000019,
]


def artifact_root():
    import os
    env = os.environ.get("VARIAX_ARTIFACT_ROOT")
    if env:
        return Path(env)
    common = subprocess.check_output(
        ["git", "-C", str(WORKTREE), "rev-parse", "--git-common-dir"], text=True
    ).strip()
    path = Path(common)
    if not path.is_absolute():
        path = (WORKTREE / path).resolve()
    return path.parent


def hex_bytes(blob):
    return bytes(blob).hex()


def pack_d(value):
    return struct.pack("<d", value)


def ulp_distance(left, right):
    if len(left) != 8 or len(right) != 8 or left == right:
        return 0 if left == right else None
    a = int.from_bytes(left, "little")
    b = int.from_bytes(right, "little")
    def ordered(bits):
        return bits - (1 << 63) if bits & (1 << 63) else (1 << 63) + ~bits & ((1 << 64) - 1)
    # Finite same-sign distance is enough for the report. NaN stays unequal.
    if (a >> 52) & 0x7FF == 0x7FF or (b >> 52) & 0x7FF == 0x7FF:
        return None
    return abs(ordered(a) - ordered(b))


class Image:
    def __init__(self, root):
        from unicorn import Uc, UC_ARCH_X86, UC_MODE_32, UC_HOOK_CODE, UC_HOOK_MEM_INVALID
        from unicorn.x86_const import (
            UC_X86_REG_EIP, UC_X86_REG_ESP, UC_X86_REG_ECX, UC_X86_REG_EAX,
            UC_X86_REG_FPCW, UC_X86_REG_FPTAG, UC_X86_REG_MXCSR, UC_X86_REG_FS_BASE,
            UC_X86_REG_ST0,
        )
        self.const = {
            "eip": UC_X86_REG_EIP, "esp": UC_X86_REG_ESP, "ecx": UC_X86_REG_ECX,
            "eax": UC_X86_REG_EAX, "fpcw": UC_X86_REG_FPCW, "fptag": UC_X86_REG_FPTAG,
            "mxcsr": UC_X86_REG_MXCSR, "fs": UC_X86_REG_FS_BASE, "st0": UC_X86_REG_ST0,
        }
        path = root / "analysis/extracted/applications/gearbox-3.72/Windows/gearbox-3.72-win/GearBox/GearBox.exe"
        binary = path.read_bytes()
        if hashlib.sha256(binary).hexdigest() != GEARBOX_SHA256:
            raise ValueError("GearBox.exe SHA-256 does not match the pinned 3.72 image")
        pe = struct.unpack_from("<I", binary, 0x3C)[0]
        if binary[pe:pe + 4] != b"PE\0\0":
            raise ValueError("GearBox.exe is not a PE")
        machine, sections = struct.unpack_from("<HH", binary, pe + 4)
        if machine != 0x14C:
            raise ValueError("GearBox.exe is not i386")
        optional = pe + 24
        if struct.unpack_from("<H", binary, optional)[0] != 0x10B:
            raise ValueError("GearBox.exe is not PE32")
        base = struct.unpack_from("<I", binary, optional + 28)[0]
        size, headers = struct.unpack_from("<II", binary, optional + 56)
        self.cpu = Uc(UC_ARCH_X86, UC_MODE_32)
        self.cpu.mem_map(base, (size + 4095) & ~4095)
        self.cpu.mem_write(base, binary[:headers])
        table = optional + struct.unpack_from("<H", binary, pe + 20)[0]
        for index in range(sections):
            _name, _virtual_size, rva, rawsize, rawoff = struct.unpack_from("<8s4I", binary, table + index * 40)
            if rawoff + rawsize > len(binary):
                raise ValueError("GearBox section extends past the file")
            self.cpu.mem_write(base + rva, binary[rawoff:rawoff + rawsize])
        for address in (WRAPPER, STACK, DONE, TRAPS, SCRATCH, TIB):
            self.cpu.mem_map(address, 0x10000)
        self.cpu.mem_write(TIB, struct.pack("<I", 0xFFFFFFFF))
        # Unicorn 2 i386 treats FS_BASE as a no-op. The SEH sites are patched
        # in the rewrite runner instead of issuing a segment access.
        self.imports = {}
        self._map_imports(base, optional, binary)
        self.pow_pairs = []
        self.body_entries = 0
        self.sse_entries = 0
        self.hz = []
        self.tag_stores = []
        self.stop_fill = False

        def forbidden(uc, address, _size, _user):
            raise RuntimeError("OS import forbidden: " + self.imports.get(address, hex(address)))

        def invalid(uc, _access, address, _size, _value, _user):
            raise RuntimeError(f"unmapped access {address:#x} at {uc.reg_read(self.const['eip']):#x}")

        def on_pow(uc, address, _size, _user):
            if address == POW_STACK_ARGS:
                esp = uc.reg_read(self.const["esp"])
                base_b = bytes(uc.mem_read(esp, 8))
                exp_b = bytes(uc.mem_read(esp + 8, 8))
                self.pow_pairs.append({"base": base_b.hex(), "exp": exp_b.hex()})
            elif address == POW_SSE_JMP:
                self.sse_entries += 1

        def on_body(uc, address, _size, _user):
            if address == POW_BODY:
                self.body_entries += 1

        def on_hz(uc, address, _size, _user):
            if address == FREQ_STORE:
                esp = uc.reg_read(self.const["esp"])
                self.hz.append(bytes(uc.mem_read(esp + 0x1C, 4)).hex())

        def on_fill(uc, address, _size, _user):
            if address == FILL and self.stop_fill:
                self._write_records(uc)

        def on_store(uc, address, _size, _user):
            if address == STORE_TAG:
                esp = uc.reg_read(self.const["esp"])
                args = struct.unpack("<IIII", bytes(uc.mem_read(esp + 4, 16)))
                blob = bytes(uc.mem_read(args[2], 12)) if args[2] else b""
                self.tag_stores.append({"args": [hex(item) for item in args], "record": blob.hex()})

        self.cpu.hook_add(UC_HOOK_CODE, forbidden, begin=TRAPS, end=TRAPS + 0xFFFF)
        self.cpu.hook_add(UC_HOOK_MEM_INVALID, invalid)
        self.cpu.hook_add(UC_HOOK_CODE, on_pow, begin=POW_DISPATCH, end=POW_RETURN)
        self.cpu.hook_add(UC_HOOK_CODE, on_body, begin=POW_BODY, end=POW_BODY)
        self.cpu.hook_add(UC_HOOK_CODE, on_hz, begin=FREQ_STORE, end=FREQ_STORE)
        self.cpu.hook_add(UC_HOOK_CODE, on_fill, begin=FILL, end=FILL)
        self.cpu.hook_add(UC_HOOK_CODE, on_store, begin=STORE_TAG, end=STORE_TAG)
        fstp = b"\xdd\x1d" + struct.pack("<I", OUTPUT) + b"\xe9" + struct.pack("<i", DONE - (FSTP + 6 + 5))
        self.cpu.mem_write(FSTP, fstp)
        self.flag = struct.unpack("<I", bytes(self.cpu.mem_read(FLAG_VA, 4)))[0]

    def _map_imports(self, base, optional, binary):
        import_rva, import_size = struct.unpack_from("<II", binary, optional + 104)

        def read_at(address, count):
            return bytes(self.cpu.mem_read(address, count))

        def cstring(address):
            out = bytearray()
            for offset in range(256):
                byte = read_at(address + offset, 1)[0]
                if byte == 0:
                    return out.decode("ascii", "replace")
                out.append(byte)
            raise ValueError("unterminated import string")

        offset = 0
        while True:
            lookup, _time, _forward, name, iat = struct.unpack("<5I", read_at(base + import_rva + offset, 20))
            if (lookup, name, iat) == (0, 0, 0):
                break
            dll = cstring(base + name)
            slot = 0
            while True:
                symbol = struct.unpack("<I", read_at(base + (lookup or iat) + slot * 4, 4))[0]
                if symbol == 0:
                    break
                label = f"ordinal-{symbol & 0xFFFF}" if symbol & 0x80000000 else cstring(base + symbol + 2)
                trap = TRAPS + len(self.imports) * 16
                self.imports[trap] = dll + "!" + label
                self.cpu.mem_write(base + iat + slot * 4, struct.pack("<I", trap))
                self.cpu.mem_write(trap, b"\xc3")
                slot += 1
            offset += 20
            if offset > import_size:
                raise ValueError("import descriptors exceed the directory")

    def reset_fpu(self, fpcw=0x27F):
        self.cpu.reg_write(self.const["fpcw"], fpcw)
        self.cpu.reg_write(self.const["fptag"], 0xFFFF)
        self.cpu.reg_write(self.const["mxcsr"], 0x1F80)

    def call(self, address, frame, ecx=None, count=2_000_000, fpcw=0x27F):
        self.reset_fpu(fpcw)
        self.cpu.mem_write(OUTPUT, b"\x00" * 8)
        self.cpu.reg_write(self.const["esp"], frame)
        if ecx is not None:
            self.cpu.reg_write(self.const["ecx"], ecx)
        self.cpu.emu_start(address, DONE, count=count, timeout=5_000_000)
        eip = self.cpu.reg_read(self.const["eip"])
        if eip != DONE:
            raise RuntimeError(f"{address:#x} stopped at {eip:#x}")
        return bytes(self.cpu.mem_read(OUTPUT, 8))

    def direct_pow(self, base, exponent, fpcw=0x27F):
        slot = SCRATCH + 0xF000
        self.cpu.mem_write(slot, pack_d(base) + pack_d(exponent))
        code_at = WRAPPER + 0x100
        code = b"\xdd\x05" + struct.pack("<I", slot) + b"\xdd\x05" + struct.pack("<I", slot + 8)
        call_at = code_at + len(code)
        code += b"\xe8" + struct.pack("<i", POW_DISPATCH - (call_at + 5))
        code += b"\xdd\x1d" + struct.pack("<I", OUTPUT)
        code += b"\xe9" + struct.pack("<i", DONE - (code_at + len(code) + 5))
        self.cpu.mem_write(code_at, code)
        self.cpu.ctl_remove_cache(code_at, code_at + len(code))
        before = len(self.pow_pairs)
        body_before = self.body_entries
        sse_before = self.sse_entries
        result = self.call(code_at, STACK + 0xE000, fpcw=fpcw)
        return {
            "base": pack_d(base).hex(),
            "exp": pack_d(exponent).hex(),
            "windows": result.hex(),
            "entered_body": self.body_entries > body_before,
            "entered_sse": self.sse_entries > sse_before,
            "captured_pairs": self.pow_pairs[before:],
        }

    def _write_records(self, uc):
        esp = uc.reg_read(self.const["esp"])
        vector = struct.unpack("<I", bytes(uc.mem_read(esp + 0x14, 4)))[0]
        buffer = struct.unpack("<I", bytes(uc.mem_read(vector + 8, 4)))[0]
        records = self.records
        blob = bytearray()
        for tag, aux, value, extra in records:
            # 0x3F30 slots are loaded with fild, so the third dword is an integer.
            # 0x3F00 slots are loaded as floats.
            third = struct.pack("<I", int(value)) if (tag & 0xFFFF0000) == 0x3F300000 else struct.pack("<f", float(value))
            blob += struct.pack("<II", tag, aux) + third + struct.pack("<I", extra)
        uc.mem_write(buffer, bytes(blob))
        uc.mem_write(vector + 0x10, struct.pack("<II", 0, len(records)))


def rust_pow(lib, base, exponent):
    value = lib.audit_rust_math(6, ctypes.c_double(base), ctypes.c_double(exponent), 0)
    return pack_d(value)


def apple_pow(apple, base, exponent):
    return pack_d(apple.evaluate("pow", base, exponent))


def compare_pair(image, apple, lib, base, exponent, fpcw=0x27F, apple_control=0x37F):
    row = image.direct_pow(base, exponent, fpcw=fpcw)
    saved = apple.control
    apple.control = apple_control
    try:
        apple_bytes = apple_pow(apple, base, exponent)
    finally:
        apple.control = saved
    row["fpcw"] = hex(fpcw)
    row["apple_fpcw"] = hex(apple_control)
    row["apple"] = apple_bytes.hex()
    row["rust_libm_0_2_16"] = rust_pow(lib, base, exponent).hex()
    windows = bytes.fromhex(row["windows"])
    apple_b = bytes.fromhex(row["apple"])
    rust_b = bytes.fromhex(row["rust_libm_0_2_16"])
    row["windows_apple_match"] = windows == apple_b
    row["windows_rust_match"] = windows == rust_b
    row["apple_rust_match"] = apple_b == rust_b
    row["windows_apple_ulp"] = ulp_distance(windows, apple_b)
    row["windows_rust_ulp"] = ulp_distance(windows, rust_b)
    captured = row["captured_pairs"]
    row["captured_input_matches_request"] = (
        len(captured) == 1 and captured[0]["base"] == row["base"] and captured[0]["exp"] == row["exp"]
    )
    del row["captured_pairs"]
    return row


def sweep_display(image):
    vtable = SCRATCH + 0x1000
    method_lo = SCRATCH + 0x2000
    method_hi = SCRATCH + 0x2100
    lo_const = SCRATCH + 0x2200
    hi_const = SCRATCH + 0x2210
    obj = SCRATCH + 0x3000
    image.cpu.mem_write(lo_const, pack_d(10.0))
    image.cpu.mem_write(hi_const, pack_d(22000.0))
    image.cpu.mem_write(method_lo, b"\xdd\x05" + struct.pack("<I", lo_const) + b"\xc3")
    image.cpu.mem_write(method_hi, b"\xdd\x05" + struct.pack("<I", hi_const) + b"\xc3")
    slots = bytearray(0x80)
    struct.pack_into("<I", slots, 0x48, method_lo)
    struct.pack_into("<I", slots, 0x50, method_hi)
    image.cpu.mem_write(vtable, bytes(slots))
    formats = []
    for code in FORMATS:
        image.cpu.mem_write(obj, struct.pack("<I", vtable) + bytes(0x1C) + struct.pack("<iii", 0, 127, code))
        rows = []
        for knob in range(128):
            image.pow_pairs.clear()
            frame = STACK + 0xE000
            image.cpu.mem_write(frame, struct.pack("<If", FSTP, float(knob)))
            try:
                result = image.call(DISPLAY, frame, ecx=obj)
                rows.append({
                    "knob": knob,
                    "result": result.hex(),
                    "pow": list(image.pow_pairs),
                })
            except Exception as error:
                rows.append({"knob": knob, "error": str(error), "pow": list(image.pow_pairs)})
                break
        formats.append({"format": hex(code), "rows": len(rows), "stopped": "error" in rows[-1], "samples": rows})
    return {
        "function": hex(DISPLAY),
        "endpoints": [0, 127],
        "stub_output_doubles": [pack_d(10.0).hex(), pack_d(22000.0).hex()],
        "stub_note": (
            "vtable+0x48 and vtable+0x50 are stubs that return the doubles 10 and 22000. "
            "Those are not values read from a GearBox object. Integer endpoints are 0 and 127, "
            "one step per printed MIDI knob position."
        ),
        "formats": formats,
    }


def sweep_frequency(image):
    image.hz.clear()
    vtable = SCRATCH + 0x4000
    stub = SCRATCH + 0x4800
    obj = SCRATCH + 0x5000
    rect = SCRATCH + 0x5100
    desc = SCRATCH + 0x5200
    points = SCRATCH + 0x5300
    image.cpu.mem_write(stub, b"\x31\xc0\xc3")
    slots = bytearray(0x100)
    struct.pack_into("<I", slots, 0xEC, stub)
    image.cpu.mem_write(vtable, bytes(slots))
    image.cpu.mem_write(obj, struct.pack("<I", vtable))
    image.cpu.mem_write(rect, struct.pack("<iiii", 0, 0, 127, 100))
    image.cpu.mem_write(points, b"\x00" * (128 * 8))
    image.cpu.mem_write(desc, struct.pack("<IIIIII", 0, 16, points, 256, 0, 0))
    frame = STACK + 0xE000
    image.cpu.mem_write(frame, struct.pack("<III", DONE, rect, desc))
    image.call(FREQ, frame, ecx=obj, count=5_000_000)
    count = struct.unpack("<I", bytes(image.cpu.mem_read(desc + 0x14, 4)))[0]
    stored = bytes(image.cpu.mem_read(points, count * 8))
    return {
        "function": hex(FREQ),
        "is_10_hz_to_22_khz_map": True,
        "span": [0, 127],
        "stub": "vtable+0xec returns 0, so the per-slot scale loop does not run",
        "stored_float32": image.hz,
        "point_count": count,
        "point_bytes": stored.hex(),
    }


def sweep_rewrite(image):
    """Run FUN_00456d50 with the object query, allocator, and record fill stubbed.

    The rewrite loop, tag tests, and scale arithmetic stay the original code.
    """
    # Replace the four fs: accesses. Stack pushes and pops stay in place.
    image.cpu.mem_write(0x456D57, b"\xb8\xff\xff\xff\xff\x90")
    image.cpu.mem_write(0x456D5E, b"\x90" * 7)
    image.cpu.mem_write(0x456DD0, b"\x90" * 7)
    image.cpu.mem_write(0x45743E, b"\x90" * 7)
    image.cpu.mem_write(QUERY, b"\xb8\x00\x00\x02\x02\xc2\x08\x00")  # mov eax, 0x02020000; ret 8
    image.cpu.mem_write(CLASSIFY, b"\xb8\x01\x00\x00\x00\xc3")
    image.cpu.mem_write(OTHER_QUERY, b"\xc2\x04\x00")
    image.cpu.mem_write(MALLOC, b"\xb8" + struct.pack("<I", SCRATCH + 0x8000) + b"\xc3")
    image.cpu.mem_write(FILL, b"\xc3")
    image.cpu.mem_write(STORE_TAG, b"\xc2\x10\x00")  # original ret 0x10
    image.records = [
        (0x3F300020, 0, 0.0, 0),
        (0x3F300020, 0, 127.0, 0),
        (0x3F300022, 0, 64.0, 0),
        (0x3F303E1E, 0, 10.0, 0),
        (0x3F303E1E, 0, 20000.0, 0),
        (0x3F000000, 0, 0.05, 0),
        (0x3F000003, 0, 1.0, 0),
        (0x3F000004, 0, 1.0, 0),
    ]
    image.stop_fill = True
    image.cpu.mem_write(SCRATCH + 0x7000, struct.pack("<III", 0, 0, 0x02020000))
    runs = []
    for name, list_ptr in (("empty_list_rewrites_id", 0), ("list_keeps_id", SCRATCH + 0x7000)):
        image.tag_stores.clear()
        image.cpu.mem_write(0x6A23CC, struct.pack("<I", list_ptr))
        image.cpu.mem_write(SCRATCH + 0x8000, b"\x00" * 0x80)
        frame = STACK + 0xC000
        image.cpu.mem_write(frame, struct.pack("<II", DONE, SCRATCH + 0x6000))
        image.cpu.mem_write(SCRATCH + 0x6000, b"\x00" * 0x40)
        try:
            image.call(REWRITE, frame, count=2_000_000)
            runs.append({"setup": name, "tag_stores": list(image.tag_stores)})
        except Exception as error:
            eip = image.cpu.reg_read(image.const["eip"])
            runs.append({
                "setup": name,
                "error": str(error),
                "eip": hex(eip),
                "tag_stores": list(image.tag_stores),
            })
    image.stop_fill = False
    return {"function": hex(REWRITE), "record_count": len(image.records), "runs": runs}


def sweep_gate(image):
    out = SCRATCH + 0xA000
    src = SCRATCH + 0xA100
    forward = []
    for knob in range(128):
        image.cpu.mem_write(src, bytes([knob]))
        image.cpu.mem_write(out, b"\x00" * 8)
        frame = STACK + 0xE000
        image.cpu.mem_write(frame, struct.pack("<IIIII", DONE, out, src, 0, 1))
        image.call(GATE, frame, count=100_000)
        flag, value = struct.unpack("<If", bytes(image.cpu.mem_read(out, 8)))
        forward.append({"input_byte": knob, "flag": flag, "float32": struct.pack("<f", value).hex()})
    reverse = []
    for db in range(0, -97, -1):
        image.cpu.mem_write(out, struct.pack("<If", 0, float(db)))
        image.cpu.mem_write(src, b"\x00")
        frame = STACK + 0xE000
        image.cpu.mem_write(frame, struct.pack("<IIIII", DONE, out, src, 0, 0))
        image.call(GATE, frame, count=100_000)
        reverse.append({"input_db": db, "byte": bytes(image.cpu.mem_read(src, 1))[0]})
    return {"function": hex(GATE), "forward_byte_0_to_127": forward, "reverse_db_0_to_neg96": reverse}


def _iff_children(data, pos, limit):
    children = []
    while pos + 8 <= limit:
        kind = data[pos:pos + 4]
        if not all(32 <= byte < 127 for byte in kind):
            break
        csize = int.from_bytes(data[pos + 4:pos + 8], "big")
        start = pos + 8
        end = start + csize
        if csize < 0 or end > len(data):
            break
        entry = {"type": kind.decode("ascii"), "size": csize}
        if kind in (b"LIST", b"FORM") and csize >= 4:
            entry["list_type"] = data[start:start + 4].decode("latin1")
            entry["children"] = _iff_children(data, start + 4, end)
        children.append(entry)
        pos = end + (csize & 1)
    return children


def _type_path(nodes, prefix=""):
    paths = []
    for node in nodes:
        here = prefix + node["type"]
        if "list_type" in node:
            here += ":" + node["list_type"]
        paths.append((here, node["size"]))
        paths.extend(_type_path(node.get("children", []), here + "/"))
    return paths


def _count_payloads(data, pos, limit, families, parm_sizes, minf_sizes, second_words, finite_floats):
    while pos + 8 <= limit:
        kind = data[pos:pos + 4]
        if not all(32 <= byte < 127 for byte in kind):
            return
        csize = int.from_bytes(data[pos + 4:pos + 8], "big")
        start = pos + 8
        end = start + csize
        if csize < 0 or end > len(data):
            return
        if kind == b"PARM":
            parm_sizes[csize] += 1
            if csize == 12:
                tag, second, _third = struct.unpack(">III", data[start:end])
                families[tag >> 16] += 1
                second_words[second if second in (0, 1) else "other"] += 1
                value = struct.unpack(">f", data[start + 8:start + 12])[0]
                if value == value and abs(value) < 1e20:
                    finite_floats[0] += 1
        elif kind == b"MINF":
            minf_sizes[csize] += 1
        elif kind in (b"LIST", b"FORM") and csize >= 4:
            _count_payloads(data, start + 4, end, families, parm_sizes, minf_sizes, second_words, finite_floats)
        pos = end + (csize & 1)


def l6t_layout(root):
    folder = root / "analysis/extracted/applications/gearbox-3.72/Windows/gearbox-3.72-win/GearBox/Data/Factory/Preset"
    files = sorted(folder.rglob("*.l6t"))
    type_counts = Counter()
    parm_families = Counter()
    parm_sizes = Counter()
    minf_sizes = Counter()
    second_words = Counter()
    finite_floats = [0]
    example = None
    names = [
        ("ascii Lo Mid", b"Lo Mid"), ("ascii Hi Mid", b"Hi Mid"),
        ("ascii Presence", b"Presence"), ("ascii Decay", b"Decay"),
        ("ascii Gate", b"Gate"), ("ascii Treble", b"Treble"),
        ("ascii Bass", b"Bass"), ("ascii Drive", b"Drive"),
        ("utf16 Lo Mid", "Lo Mid".encode("utf-16le")),
        ("utf16 Hi Mid", "Hi Mid".encode("utf-16le")),
        ("utf16 Presence", "Presence".encode("utf-16le")),
        ("utf16 Decay", "Decay".encode("utf-16le")),
    ]
    name_hits = Counter()
    x3mm = 0
    size_800 = 0
    size_1000 = 0
    for path in files:
        data = path.read_bytes()
        if data[:4] != b"FORM":
            type_counts["not-FORM"] += 1
            continue
        form_size = int.from_bytes(data[4:8], "big")
        form = data[8:12].decode("latin1")
        limit = min(len(data), 8 + form_size)
        children = _iff_children(data, 12, limit)
        for label, node_size in _type_path(children):
            type_counts[label] += 1
            if node_size == 0x800:
                size_800 += 1
            if node_size == 0x1000:
                size_1000 += 1
        _count_payloads(data, 12, limit, parm_families, parm_sizes, minf_sizes, second_words, finite_floats)
        if b"X3MM" in data or b"MM3X" in data:
            x3mm += 1
        for label, needle in names:
            if needle in data:
                name_hits[label] += 1
        if example is None:
            models = []
            for node in children:
                if node.get("list_type") == "PATC":
                    models = [len(child.get("children") or []) - 1 for child in node.get("children") or [] if child.get("list_type") == "MODL"]
            example = {
                "file_bytes": len(data),
                "form": form,
                "form_size": form_size,
                "top_level": [node["type"] + (":" + node["list_type"] if "list_type" in node else "") for node in children],
                "parm_counts_per_model": models,
            }
    return {
        "files": len(files),
        "example": example,
        "type_counts": dict(type_counts),
        "parm_be_family_counts": {hex(key): value for key, value in sorted(parm_families.items())},
        "parm_sizes": {str(key): value for key, value in sorted(parm_sizes.items())},
        "minf_sizes": {str(key): value for key, value in sorted(minf_sizes.items())},
        "parm_second_word": {str(key): value for key, value in sorted(second_words.items(), key=lambda item: str(item[0]))},
        "parm_third_word_finite_be_f32": finite_floats[0],
        "chunks_of_size_0x800": size_800,
        "chunks_of_size_0x1000": size_1000,
        "files_containing_x3mm": x3mm,
        "name_hits": {label: name_hits[label] for label, _needle in names},
    }


def execute(root):
    image = Image(root)
    apple_path = root / ".tools/issue-5-historical-runtime/libraries/libSystem.B.i386.macho"
    apple = AppleTigerMath(apple_path, control=0x37F)
    rust_so = root / RUST_SO_RELATIVE
    if not rust_so.is_file():
        raise FileNotFoundError(rust_so)
    lib = ctypes.CDLL(str(rust_so))
    lib.audit_rust_math.argtypes = [ctypes.c_int, ctypes.c_double, ctypes.c_double, ctypes.c_int]
    lib.audit_rust_math.restype = ctypes.c_double
    identity_inputs = [(2.0, 3.0), (10.0, -3.0), (10.0, -2.0), (9.0, 0.5), (4.0, 2.0)]
    identity = [compare_pair(image, apple, lib, base, exp) for base, exp in identity_inputs]
    display = sweep_display(image)
    seen = []
    known = {(row["base"], row["exp"]) for row in identity}
    for block in display["formats"]:
        for sample in block["samples"]:
            for pair in sample.get("pow", []):
                key = (pair["base"], pair["exp"])
                if key not in known:
                    known.add(key)
                    seen.append(key)
    display_pow = []
    for base_hex, exp_hex in seen:
        base = struct.unpack("<d", bytes.fromhex(base_hex))[0]
        exp = struct.unpack("<d", bytes.fromhex(exp_hex))[0]
        display_pow.append(compare_pair(image, apple, lib, base, exp))
    alternate = []
    for row in identity + display_pow:
        if row["windows_apple_match"] and row["windows_rust_match"]:
            continue
        base = struct.unpack("<d", bytes.fromhex(row["base"]))[0]
        exp = struct.unpack("<d", bytes.fromhex(row["exp"]))[0]
        wide = compare_pair(image, apple, lib, base, exp, fpcw=0x37F, apple_control=0x37F)
        apple.control = 0x27F
        try:
            apple_narrow = apple_pow(apple, base, exp).hex()
        finally:
            apple.control = 0x37F
        alternate.append({
            "base": row["base"],
            "exp": row["exp"],
            "windows_0x27f": row["windows"],
            "windows_0x37f": wide["windows"],
            "windows_0x37f_entered_body": wide["entered_body"],
            "apple_0x37f": row["apple"],
            "apple_0x27f": apple_narrow,
            "rust": row["rust_libm_0_2_16"],
            "same_windows_both_control_words": row["windows"] == wide["windows"],
            "windows_0x37f_matches_apple": wide["windows"] == row["apple"],
            "windows_0x27f_matches_apple_0x27f": row["windows"] == apple_narrow,
        })
    frequency = sweep_frequency(image)
    rewrite = sweep_rewrite(image)
    gate = sweep_gate(image)
    files = l6t_layout(root)
    def matches(rows, field):
        return sum(1 for row in rows if row.get(field))
    pow_rows = identity + display_pow
    return {
        "gearbox_sha256": GEARBOX_SHA256,
        "apple_sha256": APPLE_SHA256,
        "rust_libm": "0.2.16",
        "rust_libm_archive_sha256": LIBM_SHA256,
        "image_dat_006ab9c0": image.flag,
        "pow_dispatcher": hex(POW_DISPATCH),
        "pow_body": hex(POW_BODY),
        "fpcw": "0x27f",
        "unicorn_x87_caveat": (
            "Unicorn i386 helpers implement FYL2X, F2XM1 and FSCALE with host conversions. "
            "Guest control flow does not authenticate a physical historical x87 unit."
        ),
        "identity_pow": identity,
        "display_pow_pair_count": len(display_pow),
        "display_pow": display_pow,
        "pow_windows_apple_matches": matches(pow_rows, "windows_apple_match"),
        "pow_windows_rust_matches": matches(pow_rows, "windows_rust_match"),
        "pow_row_count": len(pow_rows),
        "control_word_note": (
            "Primary rows use FPCW 0x27f because FUN_00580bfd compares the control word "
            "with that immediate. control_word_mismatches repeats each unequal pair at 0x37f."
        ),
        "control_word_mismatches": alternate,
        "display": display,
        "frequency": frequency,
        "rewrite": rewrite,
        "gate": gate,
        "l6t": files,
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--write", action="store_true")
    args = parser.parse_args()
    fresh = execute(artifact_root())
    if args.write:
        JSON_PATH.write_text(json.dumps(fresh, indent=2) + "\n")
        print(f"wrote {JSON_PATH}")
    else:
        stored = json.loads(JSON_PATH.read_text())
        if stored != fresh:
            raise SystemExit("research/pod-x3-display.json does not match a fresh execution")
        print("display execution matches research/pod-x3-display.json")
    print(
        f"flag {fresh['image_dat_006ab9c0']} pow rows {fresh['pow_row_count']} "
        f"apple {fresh['pow_windows_apple_matches']} rust {fresh['pow_windows_rust_matches']}"
    )
    print(
        f"l6t files {fresh['l6t']['files']} parm {fresh['l6t']['parm_sizes']} "
        f"x3mm {fresh['l6t']['files_containing_x3mm']}"
    )
    for run in fresh["rewrite"]["runs"]:
        print(run["setup"], "stores", len(run.get("tag_stores", [])), run.get("error", "ok"), run.get("eip", ""))


if __name__ == "__main__":
    main()
