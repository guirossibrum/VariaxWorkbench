"""Recount POD X3 tone-field statistics and, on request, re-execute display math.

The recount reads the pinned tngbean.x3f and tnglive.x3f archives and compares
every big-endian word summary with research/pod-x3-parameters.json. It does
not write tone payloads, firmware bytes, or decompiled source.

--execute-math maps GearBox.exe and the pinned Apple libSystem 88.3.9 i386
slice into private Unicorn memory. It does not start either original process.
CPython and the host libm are not the comparison.
"""

import argparse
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

from map_x3_banks import HEADER, TONE, blocks, tone_name, word  # noqa: E402
from map_x3_container import BEAN_SHA256, LIVE_SHA256, parse_archive  # noqa: E402

JSON_PATH = WORKTREE / "research" / "pod-x3-parameters.json"
GEARBOX_SHA256 = "e643d4c497dd7030b55649b644550a4394ff78440bc06cef4513e3731f297d7d"
APPLE_SHA256 = "36f2a3fbaa04d2ddc7a7ad600c083c637ff28fcae5aa86252509742b16325358"
DB_VA = 0x4BAE30
DB_END = 0x4BAE5B
LDEXP_VA = 0x57FE90

# Tag word, value word. Roles are positions, not knob names.
BLOCKS = {
    "amp_or_preamp": {"model_word": 57, "pairs": [(60, 61), (62, 63), (64, 65), (66, 67), (68, 69), (70, 71)]},
    "stomp": {"model_word": 127, "pairs": [(130, 131), (132, 133), (134, 135), (136, 137)]},
    "mod": {"model_word": 162, "pairs": [(165, 166), (167, 168), (169, 170), (171, 172), (173, 174)]},
    "delay": {"model_word": 197, "pairs": [(202, 203), (204, 205), (206, 207), (208, 209)]},
    "reverb": {"model_word": 232, "pairs": [(235, 236), (237, 238), (239, 240), (241, 242)]},
    "wah": {"model_word": 372, "pairs": [(375, 376)]},
}


def artifact_root():
    env = Path(__import__("os").environ["VARIAX_ARTIFACT_ROOT"]) if "VARIAX_ARTIFACT_ROOT" in __import__("os").environ else None
    if env is not None:
        return env
    common = subprocess.check_output(
        ["git", "rev-parse", "--git-common-dir"], cwd=WORKTREE, text=True
    ).strip()
    common_path = Path(common)
    if not common_path.is_absolute():
        common_path = (WORKTREE / common_path).resolve()
    return common_path.parent


def load_models():
    document = json.loads((WORKTREE / "research" / "x3-models.json").read_text())
    by_id = {}
    for row in document["records"]:
        by_id[int(row["id_be"], 16)] = row
    return by_id


def iter_tones(image, version):
    for block in blocks(image, version):
        if block["tone_records"] is None or block["id"] == "0x2":
            continue
        start = int(block["file_offset"], 16) + HEADER
        for index in range(block["tone_records"]):
            base = start + index * TONE
            yield [word(image, base + 4 * slot) for slot in range(TONE // 4)]


def hex_word(value):
    return f"0x{value:08x}"


def float_word(value):
    number = struct.unpack(">f", struct.pack(">I", value))[0]
    if number != number or abs(number) > 1.0e8:
        return None
    return number


def census():
    root = artifact_root()
    bean_path = root / "vendor" / "installers" / "tngbean.x3f"
    live_path = root / "vendor" / "installers" / "tnglive.x3f"
    if not bean_path.is_file() or not live_path.is_file():
        raise FileNotFoundError(f"pinned archives are not in {root}/vendor/installers")
    by_id = load_models()
    _record, bean = parse_archive(bean_path.read_bytes(), BEAN_SHA256)
    _record, live = parse_archive(live_path.read_bytes(), LIVE_SHA256)
    bean_tones = list(iter_tones(bean, 0x02000000))
    live_tones = list(iter_tones(live, 0x02010000))
    if len(bean_tones) != len(live_tones):
        raise ValueError("bean and live unique-bank tone counts differ")
    mismatches = sum(left != right for left, right in zip(bean_tones, live_tones))
    tones = bean_tones
    columns = [Counter() for _ in range(TONE // 4)]
    this_is_tone_2 = 0
    pair_equal = Counter()
    pairs = 0
    for index, tone in enumerate(tones):
        for slot, value in enumerate(tone):
            columns[slot][value] += 1
        raw = bytearray()
        for slot in range(4):
            raw += struct.pack(">I", tone[slot])[::-1]
        if bytes(raw).split(b"\x00", 1)[0].rstrip(b" ") == b"This Is Tone 2":
            this_is_tone_2 += 1
        if index % 2 == 1:
            pairs += 1
            previous = tones[index - 1]
            for slot, value in enumerate(tone):
                if value == previous[slot]:
                    pair_equal[slot] += 1
    words = []
    for slot, column in enumerate(columns):
        top_value, top_count = column.most_common(1)[0]
        model_hits = sum(count for value, count in column.items() if value in by_id)
        entry = {
            "word": slot,
            "byte": slot * 4,
            "unique": len(column),
            "top": hex_word(top_value),
            "top_count": top_count,
            "model_id_hits": model_hits,
        }
        if len(column) <= 16:
            entry["distribution"] = []
            for value, count in column.most_common():
                row = by_id.get(value)
                entry["distribution"].append({
                    "value": hex_word(value),
                    "tones": count,
                    "kind": None if row is None else row["kind"],
                    "name": None if row is None else row["name"],
                })
        words.append(entry)
    blocks_out = {}
    for name, spec in BLOCKS.items():
        model_word = spec["model_word"]
        groups = {}
        catalog_hits = 0
        other = Counter()
        for tone in tones:
            model = tone[model_word]
            if model in by_id:
                catalog_hits += 1
            else:
                other[hex_word(model)] += 1
            signature = []
            for tag_word, _value_word in spec["pairs"]:
                signature.append(hex_word(tone[tag_word]))
            key = tuple(signature)
            bucket = groups.setdefault(key, {"tones": 0, "models": Counter()})
            bucket["tones"] += 1
            bucket["models"][model] += 1
        grouped = []
        for signature, bucket in sorted(groups.items(), key=lambda item: -item[1]["tones"]):
            models = []
            for model, count in bucket["models"].most_common():
                row = by_id.get(model)
                models.append({
                    "id": hex_word(model),
                    "kind": None if row is None else row["kind"],
                    "name": None if row is None else row["name"],
                    "tones": count,
                })
            grouped.append({
                "tags": list(signature),
                "tones": bucket["tones"],
                "models": models,
            })
        value_summaries = []
        for tag_word, value_word in spec["pairs"]:
            if value_word is None:
                column = columns[tag_word]
                top_value, top_count = column.most_common(1)[0]
                value_summaries.append({
                    "word": tag_word,
                    "unique": len(column),
                    "top": hex_word(top_value),
                    "top_count": top_count,
                    "top_float": float_word(top_value),
                })
                continue
            column = columns[value_word]
            top_value, top_count = column.most_common(1)[0]
            value_summaries.append({
                "tag_word": tag_word,
                "value_word": value_word,
                "value_unique": len(column),
                "top": hex_word(top_value),
                "top_count": top_count,
                "top_float": float_word(top_value),
            })
        blocks_out[name] = {
            "model_word": model_word,
            "model_byte": model_word * 4,
            "catalog_id_tones": catalog_hits,
            "other_model_words": [{"value": value, "tones": count} for value, count in other.most_common()],
            "values": value_summaries,
            "tag_groups": grouped,
        }
    crosswalk = json.loads((WORKTREE / "research" / "x3-model-crosswalk.json").read_text())
    kind_counts = Counter(row["kind"] for row in crosswalk)
    equal_95 = [slot for slot in range(TONE // 4) if pairs and pair_equal[slot] / pairs >= 0.95]
    return {
        "schema_version": 1,
        "issue": 508,
        "archives": {
            "bean_sha256": BEAN_SHA256,
            "live_sha256": LIVE_SHA256,
            "bean_version_word": "0x02000000",
            "live_version_word": "0x02010000",
            "duplicate_bank_skipped": "0x2",
        },
        "tone": {
            "bytes": TONE,
            "endian": "big",
            "unique_bank_tones": len(tones),
            "bean_live_word_mismatches": mismatches,
            "pairs": pairs,
            "this_is_tone_2": this_is_tone_2,
            "pair_words_equal_on_at_least_95_percent": equal_95,
        },
        "words": words,
        "blocks": blocks_out,
        "catalog": {
            "crosswalk_rows": len(crosswalk),
            "kinds": dict(sorted(kind_counts.items())),
            "midi_cc_present": sum(row["midi_cc"] is not None for row in crosswalk),
            "gallery_absent": sum(not row["gallery"]["present"] for row in crosswalk),
            "podxt_id_present": sum(row["podxt_id"] is not None for row in crosswalk),
        },
        "podxt_comparison": {
            "reference": "research/podxt-live-parameters.json",
            "podxt_tone_bytes": 160,
            "x3_tone_bytes": TONE,
            "x3_preset_bytes": TONE * 2,
            "podxt_parameter_encoding": "7-bit and 14-bit integers in a 160-byte tone",
            "x3_parameter_encoding": "big-endian model ids and 0x3f tag/float pairs in a 2048-byte tone",
        },
        "rust_encoder": {
            "present": False,
            "note": "No POD X3 tone encoder is in this tree. src/rig/hd500x_audio.rs names InternalEngineBehavior::PodX3 for an offline audio-plan branch only.",
        },
    }


def census_view(document):
    copy = dict(document)
    copy.pop("os_math", None)
    return copy


def bits_of_double(value):
    return struct.pack("<d", value).hex()


def execute_math(root):
    from unicorn import Uc, UC_ARCH_X86, UC_MODE_32, UC_HOOK_CODE, UC_HOOK_MEM_INVALID
    from unicorn.x86_const import UC_X86_REG_EIP, UC_X86_REG_ESP, UC_X86_REG_FPCW, UC_X86_REG_FPTAG, UC_X86_REG_MXCSR
    from apple_tiger_math_oracle import AppleTigerMath

    gearbox_path = root / "analysis/extracted/applications/gearbox-3.72/Windows/gearbox-3.72-win/GearBox/GearBox.exe"
    apple_path = root / ".tools/issue-5-historical-runtime/libraries/libSystem.B.i386.macho"
    binary = gearbox_path.read_bytes()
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
    wrapper, stack, done, traps = 0x20000000, 0x21000000, 0x22000000, 0x23000000
    output = wrapper + 0x1000
    twenty = output + 16
    cpu = Uc(UC_ARCH_X86, UC_MODE_32)
    cpu.mem_map(base, (size + 4095) & ~4095)
    cpu.mem_write(base, binary[:headers])
    table = optional + struct.unpack_from("<H", binary, pe + 20)[0]
    for index in range(sections):
        _name, virtual_size, rva, rawsize, rawoff = struct.unpack_from("<8s4I", binary, table + index * 40)
        if rawoff + rawsize > len(binary):
            raise ValueError("GearBox section extends past the file")
        cpu.mem_write(base + rva, binary[rawoff:rawoff + rawsize])
    for address in (wrapper, stack, done, traps):
        cpu.mem_map(address, 0x10000)
    cpu.mem_write(twenty, struct.pack("<d", 20.0))
    imports = {}

    def read_at(address, count):
        return bytes(cpu.mem_read(address, count))

    def cstring(address):
        out = bytearray()
        for offset in range(256):
            byte = read_at(address + offset, 1)[0]
            if byte == 0:
                return out.decode("ascii")
            out.append(byte)
        raise ValueError("unterminated import string")

    import_rva, import_size = struct.unpack_from("<II", binary, optional + 104)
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
            trap = traps + len(imports) * 16
            imports[trap] = dll + "!" + label
            cpu.mem_write(base + iat + slot * 4, struct.pack("<I", trap))
            cpu.mem_write(trap, b"\xc3")
            slot += 1
        offset += 20
        if offset > import_size:
            raise ValueError("import descriptors exceed the directory")

    def forbidden(uc, address, _size, _user):
        raise RuntimeError("OS import forbidden: " + imports.get(address, hex(address)))

    def invalid(uc, _access, address, _size, _value, _user):
        raise RuntimeError(f"unmapped access {address:#x} at {uc.reg_read(UC_X86_REG_EIP):#x}")

    cpu.hook_add(UC_HOOK_CODE, forbidden, begin=traps, end=traps + 0xFFFF)
    cpu.hook_add(UC_HOOK_MEM_INVALID, invalid)
    body = bytes(cpu.mem_read(DB_VA, DB_END - DB_VA + 1))
    evidence = {
        "gearbox_sha256": GEARBOX_SHA256,
        "image_base": hex(base),
        "db_function": hex(DB_VA),
        "db_has_fyl2x": b"\xd9\xf1" in body,
        "db_tail": body[-3:].hex(),
        "ldexp": hex(LDEXP_VA),
        "apple_sha256": APPLE_SHA256,
        "unicorn_x87_caveat": (
            "Unicorn i386 helpers implement FYL2X with host double conversions. "
            "Guest control flow does not authenticate a physical historical x87 unit. "
            "See docs/research/apple-tiger-math.md."
        ),
        "calls": [],
    }

    def call_windows(address, arg_bytes, control):
        fstp = b"\xdd\x1d" + struct.pack("<I", output)
        stub = fstp + b"\xe9" + struct.pack("<i", done - (wrapper + len(fstp) + 5))
        cpu.mem_write(wrapper, stub)
        cpu.ctl_remove_cache(wrapper, wrapper + len(stub))
        frame = stack + 0xE000
        cpu.mem_write(frame, struct.pack("<I", wrapper) + arg_bytes)
        cpu.reg_write(UC_X86_REG_ESP, frame)
        cpu.reg_write(UC_X86_REG_FPCW, control)
        cpu.reg_write(UC_X86_REG_FPTAG, 0xFFFF)
        cpu.reg_write(UC_X86_REG_MXCSR, 0x1F80)
        cpu.emu_start(address, done, count=1_000_000, timeout=2_000_000)
        if cpu.reg_read(UC_X86_REG_EIP) != done:
            raise RuntimeError(f"{address:#x} did not return")
        return bytes(cpu.mem_read(output, 8))

    apple = AppleTigerMath(apple_path, control=0x37F)
    if "_log10" not in apple.symbols or "_ldexp" not in apple.symbols:
        missing = [name for name in ("_log10", "_ldexp", "_floor", "_pow") if name not in apple.symbols]
        raise ValueError("Apple slice is missing " + ", ".join(missing))

    def call_apple(symbol, arg_bytes, scale_by_20):
        apple.cpu.mem_write(apple.STACK, bytes(0x10000))
        frame = apple.STACK + 0xEFFC
        apple.cpu.mem_write(frame, struct.pack("<I", apple.AFTER) + arg_bytes)
        code = b""
        if scale_by_20:
            apple.cpu.mem_write(apple.OUTPUT + 16, struct.pack("<d", 20.0))
            code += b"\xdc\x0d" + struct.pack("<I", apple.OUTPUT + 16)
        code += b"\xdd\x1d" + struct.pack("<I", apple.OUTPUT)
        code += b"\xe9" + struct.pack("<i", apple.RETURN - (apple.AFTER + len(code) + 5))
        apple.cpu.mem_write(apple.AFTER, code)
        apple.cpu.ctl_remove_cache(apple.AFTER, apple.AFTER + len(code))
        apple.cpu.reg_write(UC_X86_REG_ESP, frame)
        apple.cpu.reg_write(UC_X86_REG_FPCW, 0x37F)
        apple.cpu.reg_write(UC_X86_REG_FPTAG, 0xFFFF)
        apple.cpu.reg_write(UC_X86_REG_MXCSR, 0x1F80)
        apple.cpu.emu_start(apple.symbols[symbol], apple.RETURN, count=1_000_000, timeout=2_000_000)
        if apple.cpu.reg_read(UC_X86_REG_EIP) != apple.RETURN:
            raise RuntimeError(symbol + " did not return")
        return bytes(apple.cpu.mem_read(apple.OUTPUT, 8))

    def record(name, **payload):
        evidence["calls"].append({"name": name, **payload})

    samples = [0.0, 0.001, 0.01, 0.1, 0.5, 1.0, struct.unpack("<f", struct.pack("<f", 120 / 127))[0]]
    for sample in samples:
        sample_f = struct.unpack("<f", struct.pack("<f", sample))[0]
        row = {"input_f32": struct.pack("<f", sample_f).hex()}
        try:
            row["windows_db_function_f64"] = call_windows(DB_VA, struct.pack("<f", sample_f), 0x37F).hex()
        except Exception as error:
            row["windows_error"] = str(error)
        if sample_f != 0.0:
            try:
                row["apple_log10_times_20_f64"] = call_apple("_log10", struct.pack("<d", float(sample_f)), True).hex()
                row["apple_log10_f64"] = call_apple("_log10", struct.pack("<d", float(sample_f)), False).hex()
            except Exception as error:
                row["apple_error"] = str(error)
            if "windows_db_function_f64" in row and "apple_log10_times_20_f64" in row:
                row["full_formula_bytes_match"] = row["windows_db_function_f64"] == row["apple_log10_times_20_f64"]
        record("twenty_log10", **row)

    ldexp_samples = [(1.0, 1), (1.0, -1), (0.5, 10), (1.5, 0), (3.0, -2), (0.0, 5)]
    for value, exponent in ldexp_samples:
        row = {"input": bits_of_double(value), "exponent": exponent}
        try:
            row["windows_ldexp_f64"] = call_windows(LDEXP_VA, struct.pack("<di", value, exponent), 0x37F).hex()
        except Exception as error:
            row["windows_error"] = str(error)
        try:
            row["apple_ldexp_f64"] = call_apple("_ldexp", struct.pack("<di", value, exponent), False).hex()
        except Exception as error:
            row["apple_error"] = str(error)
        if "windows_ldexp_f64" in row and "apple_ldexp_f64" in row:
            row["bytes_match"] = row["windows_ldexp_f64"] == row["apple_ldexp_f64"]
        record("ldexp", **row)

    for name, values in (("pow", (2.0, 3.0)), ("pow", (10.0, -3.0)), ("log", (2.0,)), ("floor", (1.5,))):
        packed = struct.pack("<" + "d" * len(values), *values)
        try:
            record(name, input=packed.hex(), apple_f64=call_apple("_" + name, packed, False).hex())
        except Exception as error:
            record(name, input=packed.hex(), apple_error=str(error))
    evidence["windows_pow_status"] = (
        "unverified: GearBox.exe has no exported _pow. FUN_00580bfd uses the x87 stack and was not called."
    )
    evidence["isolated_display_status"] = (
        "FUN_00456d50, FUN_00474c10 and FUN_0047b9f0 call through objects, tables or allocation and were not executed. "
        "FUN_004bae30 is the isolated 20*log10 helper."
    )
    return evidence


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--write", action="store_true")
    parser.add_argument("--execute-math", action="store_true")
    args = parser.parse_args()
    fresh = census()
    if args.execute_math:
        fresh["os_math"] = execute_math(artifact_root())
    if args.write:
        JSON_PATH.write_text(json.dumps(fresh, indent=2) + "\n")
        print(f"wrote {JSON_PATH}")
    else:
        stored = json.loads(JSON_PATH.read_text())
        if census_view(stored) != census_view(fresh):
            raise SystemExit("research/pod-x3-parameters.json does not match a fresh archive recount")
        print("archive recount matches research/pod-x3-parameters.json")
        if args.execute_math:
            if stored.get("os_math") != fresh["os_math"]:
                raise SystemExit("os_math bytes do not match a fresh execution")
            print("os_math matches a fresh execution")
    tone = fresh["tone"]
    print(
        f"tones {tone['unique_bank_tones']} mismatches {tone['bean_live_word_mismatches']} "
        f"pairs {tone['pairs']} this_is_tone_2 {tone['this_is_tone_2']}"
    )
    for name, block in fresh["blocks"].items():
        print(
            f"{name} byte {block['model_byte']} catalog {block['catalog_id_tones']} "
            f"other {block['other_model_words'][:4]} groups {len(block['tag_groups'])}"
        )
    if "os_math" in fresh:
        math = fresh["os_math"]
        print(
            f"math base {math['image_base']} fyl2x {math['db_has_fyl2x']} tail {math['db_tail']}"
        )
        for call in math["calls"]:
            print(call["name"], {key: value for key, value in call.items() if key != "name"})


if __name__ == "__main__":
    main()
