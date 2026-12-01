"""Re-run the GearBox pow body with owned native x87 steps.

Vendor control flow stays inside Unicorn. FYL2X, F2XM1, FSCALE and FRNDINT
in the pow image are executed by scripts/x87_instruction_reference.c on this
CPU. GearBox itself is never loaded as a native process. Apple and Rust
columns are the iteration-2 bytes in research/pod-x3-display.json.

Writes research/pod-x3-x87.json with --write. With no flag, exits non-zero
if that document is missing or disagrees with a fresh run.
"""

import argparse
import json
import math
import struct
import sys
from collections import Counter
from pathlib import Path

SCRIPT_DIR = Path(__file__).resolve().parent
sys.path.insert(0, str(SCRIPT_DIR))

from execute_pod_x3_display import (  # noqa: E402
    CLASSIFY, DONE, FILL, MALLOC, OTHER_QUERY, OUTPUT, POW_DISPATCH, QUERY,
    REWRITE, SCRATCH, STACK, STORE_TAG, WRAPPER, Image, artifact_root, pack_d,
    ulp_distance,
)
from native_x87_reference import NativeX87  # noqa: E402

JSON_PATH = SCRIPT_DIR.parent / "research" / "pod-x3-x87.json"
DISPLAY_JSON = SCRIPT_DIR.parent / "research" / "pod-x3-display.json"
POW_LO = 0x580BA0
POW_HI = 0x589D50
SPILL = WRAPPER + 0x400
RELOAD = WRAPPER + 0x600
SPILL_DONE = WRAPPER + 0x800
SLOT = SCRATCH + 0xC000
OPS = {
    bytes.fromhex("d9f1"): "fyl2x",
    bytes.fromhex("d9f0"): "f2xm1",
    bytes.fromhex("d9fd"): "fscale",
    bytes.fromhex("d9fc"): "frndint",
}
OP_CODE = {"fyl2x": 1, "f2xm1": 2, "fscale": 3, "frndint": 4}
OTHER = {
    bytes.fromhex("d9f2"): "fptan",
    bytes.fromhex("d9f3"): "fpatan",
    bytes.fromhex("d9f5"): "fprem1",
    bytes.fromhex("d9f8"): "fprem",
    bytes.fromhex("d9f9"): "fyl2xp1",
    bytes.fromhex("d9fa"): "fsqrt",
    bytes.fromhex("d9fb"): "fsincos",
    bytes.fromhex("d9fe"): "fsin",
    bytes.fromhex("d9ff"): "fcos",
}


def _reg(name):
    from unicorn.x86_const import UC_X86_REG_EIP, UC_X86_REG_FPCW, UC_X86_REG_FPSW, UC_X86_REG_FPTAG
    return {"eip": UC_X86_REG_EIP, "fpcw": UC_X86_REG_FPCW, "fpsw": UC_X86_REG_FPSW,
            "fptag": UC_X86_REG_FPTAG}[name]


def stack_depth(cpu):
    fpsw = cpu.reg_read(_reg("fpsw"))
    top = (fpsw >> 11) & 7
    tag = cpu.reg_read(_reg("fptag"))
    depth = 0
    for index in range(8):
        phys = (top + index) & 7
        if ((tag >> (phys * 2)) & 3) == 3:
            break
        depth += 1
    return depth


def _jump(origin, length, target):
    return struct.pack("<i", target - (origin + length + 5))


def spill(image, depth):
    code = bytearray()
    for index in range(depth):
        code += b"\xdb\x3d" + struct.pack("<I", SLOT + index * 16)
    code += b"\xe9" + _jump(SPILL, len(code), SPILL_DONE)
    image.cpu.mem_write(SPILL, bytes(code))
    image.cpu.ctl_remove_cache(SPILL, SPILL + len(code))
    image.cpu.emu_start(SPILL, SPILL_DONE, count=depth + 3)
    if image.cpu.reg_read(_reg("eip")) != SPILL_DONE:
        raise RuntimeError("x87 spill did not finish")
    return b"".join(bytes(image.cpu.mem_read(SLOT + index * 16, 10)) for index in range(depth))


def reload(image, regs, depth):
    for index in range(depth):
        image.cpu.mem_write(SLOT + index * 16, regs[index * 10:(index + 1) * 10])
    code = bytearray()
    for index in range(depth - 1, -1, -1):
        code += b"\xdb\x2d" + struct.pack("<I", SLOT + index * 16)
    code += b"\xe9" + _jump(RELOAD, len(code), SPILL_DONE)
    image.cpu.mem_write(RELOAD, bytes(code))
    image.cpu.ctl_remove_cache(RELOAD, RELOAD + len(code))
    image.cpu.emu_start(RELOAD, SPILL_DONE, count=depth + 3)
    if image.cpu.reg_read(_reg("eip")) != SPILL_DONE:
        raise RuntimeError("x87 reload did not finish")


class NativeBody:
    def __init__(self, image, native):
        from unicorn import UC_HOOK_CODE
        self.image = image
        self.native = native
        self.pending = None
        self.sites = []
        seen = {}
        for address in range(POW_LO, POW_HI + 1):
            opcode = bytes(image.cpu.mem_read(address, 2))
            name = OPS.get(opcode) or OTHER.get(opcode)
            if name:
                seen.setdefault(name, []).append(address)
                image.cpu.hook_add(UC_HOOK_CODE, self._stop, begin=address, end=address)
                self.sites.append(address)
        self.catalog = {name: [hex(item) for item in items] for name, items in sorted(seen.items())}

    def _stop(self, uc, address, size, _user):
        self.pending = (address, size)
        uc.emu_stop()


def direct_native_pow(image, body, base, exponent):
    slot = SCRATCH + 0xF000
    image.cpu.mem_write(slot, pack_d(base) + pack_d(exponent))
    code_at = WRAPPER + 0x100
    # fld base; fld exponent; call dispatcher; fstp qword [OUTPUT]; jmp DONE
    code = b"\xdd\x05" + struct.pack("<I", slot) + b"\xdd\x05" + struct.pack("<I", slot + 8)
    call_at = code_at + len(code)
    code += b"\xe8" + struct.pack("<i", POW_DISPATCH - (call_at + 5))
    fstp_at = code_at + len(code)
    code += b"\xdd\x1d" + struct.pack("<I", OUTPUT)
    code += b"\xe9" + _jump(code_at, len(code), DONE)
    image.cpu.mem_write(code_at, code)
    image.cpu.ctl_remove_cache(code_at, code_at + len(code))
    # Intercept the harness store so the 80-bit result is also narrowed by real fstpl.
    from unicorn import UC_HOOK_CODE
    state = {"pass": False, "native": None, "depth": None}

    def on_fstp(uc, _address, _size, _user):
        if state["pass"]:
            state["pass"] = False
            return
        uc.emu_stop()

    hook = image.cpu.hook_add(UC_HOOK_CODE, on_fstp, begin=fstp_at, end=fstp_at)
    before = image.body_entries
    sse_before = image.sse_entries
    try:
        image.reset_fpu(0x27F)
        image.cpu.mem_write(OUTPUT, b"\x00" * 8)
        image.cpu.reg_write(image.const["esp"], STACK + 0xE000)
        taken = Counter()
        fpcw_seen = []
        image.cpu.emu_start(code_at, DONE, count=500_000)
        stops = 0
        while image.cpu.reg_read(_reg("eip")) != DONE:
            stops += 1
            if stops > 40:
                raise RuntimeError("native pow stopped more than 40 times")
            eip = image.cpu.reg_read(_reg("eip"))
            if eip == fstp_at and state["native"] is None:
                depth = stack_depth(image.cpu)
                regs = spill(image, depth)
                state["depth"] = depth
                state["native"] = body.native.step(5, regs[:10], 1, image.cpu.reg_read(_reg("fpcw")) & 0xFFFF).hex()
                reload(image, regs, depth)
                state["pass"] = True
                image.cpu.reg_write(_reg("eip"), fstp_at)
                image.cpu.emu_start(fstp_at, DONE, count=20)
                continue
            pending = body.pending
            if not pending or pending[0] != eip:
                raise RuntimeError(f"native pow stopped at {eip:#x}")
            opcode = bytes(image.cpu.mem_read(eip, 2))
            name = OPS.get(opcode)
            if name is None or pending[1] != 2:
                raise RuntimeError(f"bad x87 stop {opcode.hex()} at {eip:#x}")
            depth = stack_depth(image.cpu)
            live = image.cpu.reg_read(_reg("fpcw")) & 0xFFFF
            fpcw_seen.append(hex(live))
            regs = spill(image, depth)
            updated, new_depth = body.native.step(OP_CODE[name], regs, depth, live)
            reload(image, updated, new_depth)
            taken[name] += 1
            body.pending = None
            image.cpu.reg_write(_reg("eip"), eip + 2)
            image.cpu.emu_start(eip + 2, DONE, count=500_000)
    finally:
        image.cpu.hook_del(hook)
    return {
        "base": pack_d(base).hex(),
        "exp": pack_d(exponent).hex(),
        "native_fstpl": state["native"],
        "unicorn_fstp": bytes(image.cpu.mem_read(OUTPUT, 8)).hex(),
        "fstp_depth": state["depth"],
        "ops": dict(taken),
        "fpcw_seen": fpcw_seen,
        "entered_body": image.body_entries > before,
        "entered_sse": image.sse_entries > sse_before,
    }


REWRITE_X87 = (0x45726F, 0x457392, 0x4573A0, 0x4573A6, 0x4573AC)
FREE = 0x57EA1D


def complete_rewrite(image, native):
    """Finish FUN_00456d50. The file on disk is not patched.

    Address 0 is a stand-in TIB because this Unicorn build ignores FS_BASE.
    The parameter map at object+0xb4 gets an empty sentinel so the lookup
    returns not-found and the following arithmetic still runs. operator
    delete is a one-byte return so the epilogue can restore the SEH slot.
    """
    from unicorn import UC_HOOK_CODE
    try:
        image.cpu.mem_map(0, 0x1000)
    except Exception:
        pass
    image.cpu.mem_write(0, struct.pack("<I", 0xFFFFFFFF) + bytes(0x40))
    image.cpu.mem_write(0x456D57, b"\xb8\xff\xff\xff\xff\x90")
    image.cpu.mem_write(0x456D5E, b"\x90" * 7)
    image.cpu.mem_write(0x456DD0, b"\x90" * 7)
    image.cpu.mem_write(0x45743E, b"\x90" * 7)
    image.cpu.mem_write(QUERY, b"\xb8\x00\x00\x02\x02\xc2\x08\x00")
    image.cpu.mem_write(CLASSIFY, b"\xb8\x01\x00\x00\x00\xc3")
    image.cpu.mem_write(OTHER_QUERY, b"\xc2\x04\x00")
    image.cpu.mem_write(MALLOC, b"\xb8" + struct.pack("<I", SCRATCH + 0x8000) + b"\xc3")
    image.cpu.mem_write(FILL, b"\xc3")
    image.cpu.mem_write(STORE_TAG, b"\xc2\x10\x00")
    image.cpu.mem_write(FREE, b"\xc3")
    image.cpu.ctl_remove_cache(FREE, FREE + 1)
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
    pending = {}

    def on_x87(uc, address, size, _user):
        pending["hit"] = (address, size)
        uc.emu_stop()

    hooks = [
        image.cpu.hook_add(UC_HOOK_CODE, on_x87, begin=address, end=address)
        for address in REWRITE_X87
    ]
    sentinel = SCRATCH + 0x9000
    node = bytearray(0x40)
    struct.pack_into("<I", node, 4, sentinel)
    node[0x31] = 1
    image.cpu.mem_write(sentinel, bytes(node))
    image.cpu.mem_write(SCRATCH + 0x7000, struct.pack("<III", 0, 0, 0x02020000))
    runs = []
    try:
        for name, list_ptr in (("empty_list_rewrites_id", 0), ("list_keeps_id", SCRATCH + 0x7000)):
            image.tag_stores.clear()
            image.cpu.mem_write(0x6A23CC, struct.pack("<I", list_ptr))
            image.cpu.mem_write(SCRATCH + 0x8000, b"\x00" * 0x80)
            obj = SCRATCH + 0x6000
            image.cpu.mem_write(obj, b"\x00" * 0x200)
            image.cpu.mem_write(obj + 0xB8, struct.pack("<I", sentinel))
            frame = STACK + 0xC000
            image.cpu.mem_write(frame, struct.pack("<II", DONE, obj))
            image.reset_fpu(0x27F)
            taken = Counter()
            image.cpu.reg_write(image.const["esp"], frame)
            image.cpu.emu_start(REWRITE, DONE, count=2_000_000)
            stopped = None
            while image.cpu.reg_read(_reg("eip")) != DONE:
                eip = image.cpu.reg_read(_reg("eip"))
                hit = pending.get("hit")
                if not hit or hit[0] != eip:
                    stopped = hex(eip)
                    break
                opcode = bytes(image.cpu.mem_read(eip, 2))
                opname = OPS.get(opcode)
                if opname is None or hit[1] != 2:
                    stopped = f"bad x87 {opcode.hex()} at {eip:#x}"
                    break
                depth = stack_depth(image.cpu)
                live = image.cpu.reg_read(_reg("fpcw")) & 0xFFFF
                regs = spill(image, depth)
                updated, new_depth = native.step(OP_CODE[opname], regs, depth, live)
                reload(image, updated, new_depth)
                taken[opname] += 1
                pending.clear()
                image.cpu.reg_write(_reg("eip"), eip + 2)
                image.cpu.emu_start(eip + 2, DONE, count=2_000_000)
            runs.append({
                "setup": name,
                "returned": image.cpu.reg_read(_reg("eip")) == DONE and stopped is None,
                "stopped": stopped,
                "native_ops": dict(taken),
                "tag_stores": list(image.tag_stores),
            })
    finally:
        for hook in hooks:
            image.cpu.hook_del(hook)
        image.stop_fill = False
    return {
        "function": hex(REWRITE),
        "returned_to_caller": all(run["returned"] for run in runs),
        "sentinel": "empty map node at object+0xb8, isnil at node+0x31",
        "free_stub": hex(FREE),
        "tib": "linear address 0 stands in for FS because FS_BASE is ignored",
        "runs": runs,
    }


def rows_from_display():
    stored = json.loads(DISPLAY_JSON.read_text())
    rows = []
    for group, items in (("identity", stored["identity_pow"]), ("display", stored["display_pow"])):
        for item in items:
            rows.append({
                "group": group,
                "base": item["base"],
                "exp": item["exp"],
                "stored_windows": item["windows"],
                "apple": item["apple"],
                "rust": item["rust_libm_0_2_16"],
            })
    return stored, rows


def execute(limit=None):
    root = artifact_root()
    image = Image(root)
    native = NativeX87()
    # Owned helper self-check: 2 * log2(3) on this CPU, 80-bit, both control words.
    three = bytes.fromhex("00000000000000c00040")
    two = bytes.fromhex("00000000000000800040")
    check_27, depth_27 = native.step(1, three + two, 2, 0x27F)
    check_37, depth_37 = native.step(1, three + two, 2, 0x37F)
    if check_27.hex() != "d043ebfd1c0de0ca0040" or depth_27 != 1 or check_27 != check_37 or depth_37 != 1:
        raise RuntimeError("owned FYL2X self-check did not match the probed 2*log2(3) tbyte")
    body = NativeBody(image, native)
    stored, rows = rows_from_display()
    if limit is not None:
        rows = rows[:limit]
    fresh = []
    for index, row in enumerate(rows):
        base = struct.unpack("<d", bytes.fromhex(row["base"]))[0]
        exponent = struct.unpack("<d", bytes.fromhex(row["exp"]))[0]
        result = direct_native_pow(image, body, base, exponent)
        native_b = bytes.fromhex(result["native_fstpl"])
        apple_b = bytes.fromhex(row["apple"])
        rust_b = bytes.fromhex(row["rust"])
        stored_b = bytes.fromhex(row["stored_windows"])
        print(
            f"{index + 1}/{len(rows)} {row['group']} native {result['native_fstpl']} "
            f"stored {row['stored_windows']} ops {result['ops']}",
            flush=True,
        )
        result.update({
            "group": row["group"],
            "stored_windows": row["stored_windows"],
            "apple": row["apple"],
            "rust": row["rust"],
            "native_matches_stored_windows": native_b == stored_b,
            "native_matches_unicorn_fstp": result["native_fstpl"] == result["unicorn_fstp"],
            "native_matches_apple": native_b == apple_b,
            "native_matches_rust": native_b == rust_b,
            "stored_matches_apple": stored_b == apple_b,
            "native_apple_ulp": ulp_distance(native_b, apple_b),
            "native_rust_ulp": ulp_distance(native_b, rust_b),
            "native_stored_ulp": ulp_distance(native_b, stored_b),
        })
        fresh.append(result)
    old_gaps = [row for row in fresh if not row["stored_matches_apple"]]
    survived = [row for row in old_gaps if not row["native_matches_apple"]]
    opened = [row for row in fresh if row["stored_matches_apple"] and not row["native_matches_apple"]]
    display_index = 0
    float32_mismatches = 0
    pow_float32_mismatches = 0
    scaled_float32_mismatches = 0
    integer_mismatches = 0
    text_mismatches = {"%.0f": 0, "%.1f": 0, "%.2f": 0, "%.3f": 0, "%.6f": 0}
    for row in fresh:
        if row["group"] != "display":
            row["knob"] = None
            row["display_exponent"] = None
            continue
        row["knob"] = display_index % 128
        row["display_exponent"] = 0.5 if display_index < 128 else 2.0
        display_index += 1
        values = [struct.unpack("<d", bytes.fromhex(row[key]))[0] for key in ("native_fstpl", "apple", "rust")]
        scaled = [value * 21990.0 + 10.0 for value in values]
        pow_bits = {struct.pack("<f", value) for value in values}
        scaled_bits = {struct.pack("<f", value) for value in scaled}
        if len(pow_bits) != 1:
            pow_float32_mismatches += 1
        if len(scaled_bits) != 1:
            scaled_float32_mismatches += 1
        if len(pow_bits) != 1 or len(scaled_bits) != 1:
            float32_mismatches += 1
        truncs = {math.trunc(value) for value in scaled}
        rounds = {math.floor(value + 0.5) for value in scaled}
        if len(truncs) != 1 or len(rounds) != 1:
            integer_mismatches += 1
        for places, label in ((0, "%.0f"), (1, "%.1f"), (2, "%.2f"), (3, "%.3f"), (6, "%.6f")):
            if len({format(value, f".{places}f") for value in scaled}) != 1:
                text_mismatches[label] += 1
    differing = []
    for row in fresh:
        if row["native_matches_apple"] and row["native_matches_rust"]:
            continue
        differing.append({
            "group": row["group"],
            "knob": row["knob"],
            "display_exponent": row["display_exponent"],
            "native_fstpl": row["native_fstpl"],
            "apple": row["apple"],
            "rust": row["rust"],
            "stored_windows": row["stored_windows"],
            "native_apple_ulp": row["native_apple_ulp"],
            "native_rust_ulp": row["native_rust_ulp"],
            "native_stored_ulp": row["native_stored_ulp"],
        })
    # A fresh image keeps the pow-body stop hooks off this run.
    rewrite = None if limit is not None else complete_rewrite(Image(root), native)
    return {
        "gearbox_sha256": stored["gearbox_sha256"],
        "apple_sha256": stored["apple_sha256"],
        "rust_libm": stored["rust_libm"],
        "rust_libm_archive_sha256": stored["rust_libm_archive_sha256"],
        "native_x87": native.record,
        "scope": (
            "Owned FYL2X, F2XM1, FSCALE, FRNDINT and the final FSTPL run as real "
            "instructions on this CPU. Guest control flow, loads, stores and the "
            "remaining x87 arithmetic stay in Unicorn. This is one current CPU, "
            "not every historical Intel CPU, and not vendor code."
        ),
        "fyl2x_self_check_tbyte": check_27.hex(),
        "opcode_sites": body.catalog,
        "hooked_sites": [hex(item) for item in body.sites],
        "row_count": len(fresh),
        "old_windows_apple_gaps": len(old_gaps),
        "gaps_surviving_native_x87": len(survived),
        "gaps_opened_native_x87": len(opened),
        "double_rows_still_differing": differing,
        "knob_float32_mismatches": float32_mismatches,
        "knob_pow_float32_mismatches": pow_float32_mismatches,
        "knob_scaled_float32_mismatches": scaled_float32_mismatches,
        "knob_scaled_integer_mismatches": integer_mismatches,
        "knob_scaled_text_mismatches": text_mismatches,
        "display_text_note": (
            "Float32, trunc, and half-up integer counts narrow the three doubles "
            "in this process. The %.Nf counts format the affine value "
            "pow*(22000-10)+10 with Python format. GearBox sprintf was not executed. "
            "Endpoints 10 and 22000 are the frequency-map constants and the iteration-2 harness, "
            "not a proof for every control."
        ),
        "scale_endpoints": [10.0, 22000.0],
        "native_matches_stored_windows": sum(row["native_matches_stored_windows"] for row in fresh),
        "native_matches_unicorn_fstp": sum(row["native_matches_unicorn_fstp"] for row in fresh),
        "native_matches_apple": sum(row["native_matches_apple"] for row in fresh),
        "native_matches_rust": sum(row["native_matches_rust"] for row in fresh),
        "rows": fresh,
        "rewrite": rewrite,
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--write", action="store_true")
    parser.add_argument("--limit", type=int)
    parser.add_argument("--rewrite-only", action="store_true")
    args = parser.parse_args()
    if args.rewrite_only:
        image = Image(artifact_root())
        native = NativeX87()
        report = complete_rewrite(image, native)
        for run in report["runs"]:
            print(run["setup"], "returned", run["returned"], "stopped", run["stopped"],
                  "ops", run["native_ops"], "stores", len(run["tag_stores"]))
            for store in run["tag_stores"]:
                print(" ", store["args"], store["record"])
        return
    fresh = execute(args.limit)
    if args.limit is not None:
        print(json.dumps({key: value for key, value in fresh.items() if key != "rows"}, indent=2))
        for row in fresh["rows"]:
            print(row["group"], row["base"], row["exp"], "native", row["native_fstpl"],
                  "stored", row["stored_windows"], "ops", row["ops"],
                  "fstp", row["unicorn_fstp"], "depth", row["fstp_depth"])
        return
    if args.write:
        JSON_PATH.write_text(json.dumps(fresh, indent=2) + "\n")
        print(f"wrote {JSON_PATH}")
    else:
        stored = json.loads(JSON_PATH.read_text())
        if stored != fresh:
            raise SystemExit("research/pod-x3-x87.json does not match a fresh execution")
        print("x87 execution matches research/pod-x3-x87.json")
    print(
        f"rows {fresh['row_count']} old gaps {fresh['old_windows_apple_gaps']} "
        f"surviving {fresh['gaps_surviving_native_x87']} "
        f"native==stored {fresh['native_matches_stored_windows']}"
    )


if __name__ == "__main__":
    main()
