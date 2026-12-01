"""Derive the 1,092-word Tyler Variax program and compare it with firmware 2.23.

The host procedure is Workbench HD 2.15 ``WB2Preset::UpdatePatchStruct``:
copy a 4,368-byte body asset, overlay three 120-byte pickup assets, then
encode the preset parameters. This script checks that procedure against all
60 factory programs. It does not open a device or write vendor bytes.
"""

import argparse
import hashlib
import json
import math
import struct
from pathlib import Path

from map_jtv_container import parse
from map_jtv_programs import PROGRAM_BYTES, SECTOR_BYTES

PROGRAM_WORDS = PROGRAM_BYTES // 3
BODY_BYTES = 0x1110
PICKUP_BYTES = 0x78
PATCH_BASE = 0x42C
TONE_WORD = (0x4BC - PATCH_BASE) // 4
ENABLE_WORD = (0x13C4 - PATCH_BASE) // 4
COMPLEMENT_WORD = (0x14D4 - PATCH_BASE) // 4
PITCH_MIX_WORD = (0xFEC - PATCH_BASE) // 4
NAME_WORD = (0x1178 - PATCH_BASE) // 4
FLAG_12 = 0x80010
EQ_HEADER = (686, 688, 690)
# Little-endian immediate pairs stored by BodyAssetDataToPatchStruct.
EQ_HEADER_VALUES = (0x174, 0x174, 0x174, 0x151, 0x151, 0x14F)

MAC_TABLES = {
    "BODY": 0x10014B9A8,
    "PUP1": 0x10014B7E0,
    "PUP2": 0x10014B618,
    "PUP3": 0x10014B450,
    "STRG": 0x10014B288,
    "ALTT": 0x10014B0C0,
    "PIFX": 0x10014AEF8,
    "SYST": 0x10014AD30,
}
MAC_SHA256 = "531bbcf1a187afe4243c9e48af491acb64841f3986383bb099c69fd9a0be1fe8"
ASSET_SHA256 = "80286d1101f879affe3ebacc629d229e9690d9f0febd829778ca5a9baab9cfd3"
BUNDLE_SHA256 = "aa39230491ceee7f49db8b1b7aca0d721ab6654d2b433b4e512b81d76fa48d1f"
EQ_ADDRESS = 0x1000E9EE0
GROUP_ORDER = ("BODY", "PUP1", "PUP2", "PUP3", "STRG", "ALTT", "PIFX", "SYST")
PICKUP_INDEX = {"PUP1": 0, "PUP2": 1, "PUP3": 2}
FLOAT_KIND = {2: "scalar", 3: "pitch", 4: "pickup-gain", 5: "preset-volume"}


def macho_segments(blob):
    if struct.unpack_from("<I", blob)[0] != 0xFEEDFACF:
        raise ValueError("expected a little-endian 64-bit Mach-O")
    commands = struct.unpack_from("<I", blob, 16)[0]
    cursor = 32
    segments = []
    for _ in range(commands):
        command, size = struct.unpack_from("<II", blob, cursor)
        if command == 0x19:
            segments.append(struct.unpack_from("<QQQQ", blob, cursor + 24))
        cursor += size
    return segments


def image_slice(blob, segments, address, size):
    for virtual, virtual_size, file_offset, _file_size in segments:
        if virtual <= address < virtual + virtual_size:
            offset = file_offset + (address - virtual)
            return blob[offset:offset + size]
    raise ValueError(f"address {address:#x} is outside the Mach-O")


def param_table(blob, segments, address):
    raw = image_slice(blob, segments, address, 0x20 * 16)
    entries = []
    for index in range(16):
        entry = raw[index * 0x20:(index + 1) * 0x20]
        kind, _ignored, value_type, integer_default = struct.unpack_from("<iiii", entry)
        float_default = struct.unpack_from("<f", entry, 0x10)[0]
        patch_offset = struct.unpack_from("<q", entry, 0x18)[0]
        entries.append({
            "kind": kind,
            "type": value_type,
            "integer_default": integer_default,
            "float_default": float_default,
            "patch_offset": patch_offset,
        })
        if value_type == 2:
            return entries
    raise ValueError(f"parameter table at {address:#x} has no terminator")


def float32(value):
    return struct.unpack("<f", struct.pack("<f", value))[0]


def quantize(value):
    """SSE clamp to [-1, 1], scale by 2^23-1, then truncating round-half away."""
    clamped = min(1.0, max(-1.0, float32(value)))
    scaled = float(float32(clamped)) * 8388607.0
    scaled += -0.5 if clamped < 0.0 else 0.5
    return math.trunc(scaled) & 0xFFFFFF


def vxfloat(value):
    bits = struct.unpack("<I", struct.pack("<f", float32(value)))[0]
    if bits & 0x7FFFFFFF == 0:
        return 0, 0
    exponent = ((bits >> 23) & 0xFF) + 1
    if bits & 0x80000000:
        mantissa = ((bits >> 1) & 0x3FFFFF) | ((bits >> 8) & 0x800000)
        mantissa ^= 0x3FFFFF
    else:
        mantissa = ((bits >> 1) & 0x3FFFFF) | 0x400000
    return exponent & 0xFFFFFF, mantissa & 0xFFFFFF


def scalar_word(value):
    return quantize(value)


def pitch_word(value):
    return quantize(float32(value) / 12.0)


def gain_word(value):
    linear = math.pow(10.0, float(float32(value)) / 20.0) * 0.0625
    return quantize(float32(linear))


def volume_word(value):
    linear = math.pow(10.0, float(float32(value)) / 20.0) * 0.5
    return quantize(float32(linear))


def tone_byte(value):
    scaled = float32(value) * 255.0 + 0.5
    return math.trunc(float32(scaled)) & 0xFF


CONVERTERS = {
    "scalar": scalar_word,
    "pitch": pitch_word,
    "pickup-gain": gain_word,
    "preset-volume": volume_word,
    "vxfloat": vxfloat,
}


def chunks(data, start, end):
    while start + 8 <= end:
        tag, length = struct.unpack_from(">4sI", data, start)
        body = start + 8
        stop = body + length
        if stop > end:
            raise ValueError(f"IFF chunk {tag!r} exceeds its parent")
        yield tag, body, stop
        start = stop


def asset_models(blob):
    if hashlib.sha256(blob).hexdigest() != ASSET_SHA256:
        raise ValueError("expected the Workbench HD 2.15 WB2Base.ast")
    models = {}
    for tag, body, stop in chunks(blob, 12, len(blob)):
        if tag != b"LIST" or blob[body:body + 4] != b"MDEF":
            continue
        info = data = None
        for child, child_body, child_stop in chunks(blob, body + 4, stop):
            if child == b"MINF":
                info = (child_body, child_stop)
            elif child == b"MDAT":
                data = (child_body, child_stop)
        host_id = struct.unpack_from(">I", blob, info[0])[0]
        name = blob[info[0] + 4:info[1]].split(b"\0", 1)[0].decode("ascii")
        decoded_size, stored_size, encryption, compression = struct.unpack_from(">IIBB", blob, data[0])
        payload = blob[data[0] + 16:data[1]]
        if (encryption, compression, stored_size, len(payload), decoded_size) != (0, 0, len(payload), decoded_size, decoded_size):
            raise ValueError(f"model {name} is not a plain stored payload")
        if len(payload) not in (BODY_BYTES, PICKUP_BYTES):
            raise ValueError(f"model {name} has unexpected size {len(payload)}")
        models[host_id] = {"name": name, "payload": payload}
    if len(models) != 58:
        raise ValueError(f"expected 58 models, found {len(models)}")
    return models


def bundle_presets(blob):
    if hashlib.sha256(blob).hexdigest() != BUNDLE_SHA256:
        raise ValueError("expected the Workbench HD 2.15 factory bundle")
    found = []

    def walk(start, end):
        for tag, body, stop in chunks(blob, start, end):
            if tag == b"FORM" and blob[body:body + 4] == b"WB2P":
                found.append((body + 4, stop))
            elif tag in (b"FORM", b"LIST"):
                walk(body + 4, stop)

    walk(0, len(blob))
    presets = []
    for start, end in found:
        groups = {}
        name = None

        def collect(region_start, region_end):
            nonlocal name
            for tag, body, stop in chunks(blob, region_start, region_end):
                if tag == b"INAM" and name is None:
                    name = blob[body:stop].split(b"\0", 1)[0].decode("ascii")
                elif tag == b"LIST":
                    groups.setdefault(blob[body:body + 4], []).extend(chunks(blob, body + 4, stop))
                    collect(body + 4, stop)

        collect(start, end)
        parameters = {}
        for group, fields in groups.items():
            values = {}
            for tag, body, stop in fields:
                if tag != b"PARM" or stop - body != 12:
                    continue
                index, kind, raw = struct.unpack_from(">III", blob, body)
                if kind == 0:
                    values[index] = ("int", raw if raw < 0x80000000 else raw - 0x100000000)
                elif kind == 1:
                    values[index] = ("float", struct.unpack("<f", struct.pack("<I", raw))[0])
                else:
                    raise ValueError(f"unexpected parameter kind {kind}")
            parameters[group.decode("ascii")] = values
        presets.append({"name": name, "parameters": parameters})
    if len(presets) != 60:
        raise ValueError(f"expected 60 factory presets, found {len(presets)}")
    return presets


def firmware_programs(archive):
    _chunks, regions, data = parse(archive)
    _kind, _version, offset, size = next(region for region in regions if region[0] == 1)
    programs = []
    for index in range(60):
        start = offset + index * SECTOR_BYTES
        program = data[start:start + PROGRAM_BYTES]
        programs.append(program_words(program))
    tail = []
    tail_start = offset + 60 * SECTOR_BYTES
    for index in range(5):
        start = tail_start + index * PROGRAM_BYTES
        tail.append(program_words(data[start:start + PROGRAM_BYTES]))
    return programs, tail


def program_words(program):
    return [int.from_bytes(program[index:index + 3], "little") for index in range(0, PROGRAM_BYTES, 3)]


def pack_name(name):
    text = name.encode("ascii").ljust(18)
    if len(text) != 18:
        raise ValueError(f"program name {name!r} exceeds 18 bytes")
    return [int.from_bytes(text[index:index + 3][::-1], "little") for index in range(0, 18, 3)]


def asset_words(payload):
    return [struct.unpack_from("<I", payload, index)[0] for index in range(0, len(payload), 4)]


class ProgramImage:
    def __init__(self, eq_words):
        self.words = [0] * PROGRAM_WORDS
        self.full = [0] * PROGRAM_WORDS
        self.source = ["unset"] * PROGRAM_WORDS
        self.eq_words = eq_words

    def put(self, index, value, source):
        if not 0 <= index < PROGRAM_WORDS:
            raise ValueError(f"word {index} is outside the program")
        self.full[index] = value & 0xFFFFFFFF
        self.words[index] = value & 0xFFFFFF
        self.source[index] = source

    def load_body(self, payload):
        for index, value in enumerate(asset_words(payload)):
            self.put(index, value, "body-asset")
        if self.full[1] & FLAG_12 != FLAG_12:
            for index, value in enumerate(EQ_HEADER_VALUES):
                self.put(EQ_HEADER[0] + index, value, "body-default-12-eq")
            for index, value in enumerate(self.eq_words):
                self.put(692 + index, value, "body-default-12-eq")

    def load_pickup(self, position, payload):
        values = asset_words(payload)
        if len(values) != 30:
            raise ValueError("pickup asset is not 30 words")
        self.put(905 + position, values[0], f"pickup-asset:{position}")
        for index, value in enumerate(values[1:]):
            self.put(911 + position * 29 + index, value, f"pickup-asset:{position}")


def apply_parameter(image, tables, models, group, index, stored):
    kind, value = stored
    entry = tables[group][index]
    if entry["type"] == 2:
        raise ValueError(f"{group} parameter {index} is the terminator")
    if kind == "int" and entry["type"] != 0:
        raise ValueError(f"{group} parameter {index} kind does not match the table")
    if kind == "float" and entry["type"] != 1:
        raise ValueError(f"{group} parameter {index} kind does not match the table")
    if entry["patch_offset"] == 0:
        apply_special(image, models, group, index, value)
        return
    word = entry["patch_offset"] // 4
    if entry["type"] == 0:
        image.put(word, value & 0xFFFFFF, f"param:{group}:{index}:int")
        return
    conversion = tables[group][index + 1]["kind"]
    name = FLOAT_KIND.get(conversion, "vxfloat")
    encoded = CONVERTERS[name](value)
    if name == "vxfloat":
        image.put(word, encoded[0], f"param:{group}:{index}:vxfloat")
        image.put(word + 1, encoded[1], f"param:{group}:{index}:vxfloat")
    else:
        image.put(word, encoded, f"param:{group}:{index}:{name}")
    if group == "PIFX" and 7 <= index <= 12:
        image.put(PITCH_MIX_WORD + index - 7, scalar_word(1.0 - value), f"param:PIFX:{index}:scalar-complement")
    if group == "BODY" and index == 10:
        image.put(COMPLEMENT_WORD, scalar_word(1.0 - value), "param:BODY:10:scalar-complement")


def apply_special(image, models, group, index, value):
    if group == "BODY" and index == 0:
        image.load_body(models[value]["payload"])
    elif group == "BODY" and index == 5:
        image.words[TONE_WORD] = (image.words[TONE_WORD] & 0xFFFFFF00) | tone_byte(value)
        image.full[TONE_WORD] = image.words[TONE_WORD]
        image.source[TONE_WORD] = "param:BODY:5:tone-byte"
    elif group == "BODY" and index == 6:
        word = image.words[TONE_WORD]
        word = word | 0x1FF if value == 0 else word & 0xFFFFFEFF
        image.put(TONE_WORD, word, "param:BODY:5+6:tone")
    elif group in PICKUP_INDEX and index == 0:
        image.load_pickup(PICKUP_INDEX[group], models[value]["payload"])
    elif group in PICKUP_INDEX and index == 1:
        current = convert_enable(image.words[ENABLE_WORD])
        bit = 1 << PICKUP_INDEX[group]
        current = current & ~bit if value == 0 else current | bit
        if current == 7:
            current = 3 if PICKUP_INDEX[group] == 0 else 6
        image.put(ENABLE_WORD, convert_enable(current), "param:PUP:1:enable")
    elif group == "PIFX" and index == 0:
        word = image.full[1]
        word = word | FLAG_12 if value else word & ~FLAG_12
        image.put(1, word, "param:PIFX:0:pitch-enable")
    else:
        raise ValueError(f"unhandled special {group} parameter {index}")


def convert_enable(value):
    if value == 3:
        return 4
    if value == 4:
        return 3
    return value


def render_preset(preset, tables, models, eq_words):
    image = ProgramImage(eq_words)
    image.put(ENABLE_WORD, 0, "cleared-before-pickups")
    for group in GROUP_ORDER:
        if group == "PUP1":
            image.put(ENABLE_WORD, 0, "cleared-before-pickups")
        for index in sorted(preset["parameters"][group]):
            apply_parameter(image, tables, models, group, index, preset["parameters"][group][index])
    for offset, word in enumerate(pack_name(preset["name"])):
        image.put(NAME_WORD + offset, word, "name")
    return image


def checksum(words):
    return sum(words[:-1]) & 0xFFFFFF


def source_ranges(sources):
    ranges = []
    start = 0
    for index, source in enumerate(sources + [None]):
        if index == 0:
            continue
        if source != sources[start]:
            ranges.append({
                "word_start": start,
                "word_end_inclusive": index - 1,
                "words": index - start,
                "y_address": f"Y:0x{0x1117 + start:04X}",
                "source": sources[start],
            })
            start = index
    return ranges


def high_bytes(payload):
    return sum(value > 0xFFFFFF for value in asset_words(payload))


def math_imports(blob, segments):
    stubs = {}
    text = None
    for virtual, virtual_size, file_offset, file_size in segments:
        if virtual == 0x100000000:
            text = (virtual, blob[file_offset:file_offset + file_size])
    # The six libSystem math symbols and the lazy-pointer addresses observed
    # in this executable's bind table. The scan below binds each pointer to
    # its stub instead of trusting a hand-copied call site.
    pointers = {
        0x100139F30: "cos",
        0x100139F38: "cosf",
        0x100139F78: "log10",
        0x100139FC0: "pow",
        0x10013A0C8: "sin",
        0x10013A0D0: "sinf",
    }
    for virtual, virtual_size, file_offset, file_size in segments:
        window = blob[file_offset:file_offset + file_size]
        for relative in range(len(window) - 6):
            if window[relative:relative + 2] != b"\xff\x25":
                continue
            address = virtual + relative
            displacement = struct.unpack_from("<i", window, relative + 2)[0]
            target = address + 6 + displacement
            if target in pointers:
                stubs[address] = pointers[target]
    calls = {name: [] for name in pointers.values()}
    if text is None:
        raise ValueError("Mach-O text segment was not found")
    base, code = text
    for relative in range(len(code) - 5):
        if code[relative] != 0xE8:
            continue
        address = base + relative
        target = address + 5 + struct.unpack_from("<i", code, relative + 1)[0]
        if target in stubs:
            calls[stubs[target]].append(address)
    return {"stub_count": len(stubs), "call_counts": {name: len(items) for name, items in calls.items()}}


def emulate_mac_conversions(blob, samples, pow_function=None):
    from unicorn import Uc, UC_ARCH_X86, UC_MODE_64, UC_HOOK_CODE, UC_HOOK_MEM_UNMAPPED
    from unicorn.x86_const import (
        UC_X86_REG_EAX, UC_X86_REG_RIP, UC_X86_REG_RSP, UC_X86_REG_XMM0, UC_X86_REG_XMM1,
        UC_X86_REG_MXCSR,
    )

    segments = macho_segments(blob)
    engine = Uc(UC_ARCH_X86, UC_MODE_64)
    for virtual, virtual_size, file_offset, file_size in segments:
        # The Mach-O page-zero segment covers the low 4 GiB and has no file
        # bytes. Mapping it would hide the halt and stack pages.
        if file_size == 0 or virtual == 0:
            continue
        mapped = (virtual_size + 0xFFF) & ~0xFFF
        engine.mem_map(virtual, mapped)
        engine.mem_write(virtual, blob[file_offset:file_offset + file_size])
    engine.mem_map(0x200000000, 0x200000)
    halt = 0x200000000
    stack = 0x200010000
    pow_stub = log_stub = None
    imports = math_imports(blob, segments)
    # Recover the stub addresses by the same scan used for the call inventory.
    pointers = {0x100139F78: "log10", 0x100139FC0: "pow"}
    for virtual, virtual_size, file_offset, file_size in segments:
        window = blob[file_offset:file_offset + file_size]
        for relative in range(len(window) - 6):
            if window[relative:relative + 2] != b"\xff\x25":
                continue
            address = virtual + relative
            displacement = struct.unpack_from("<i", window, relative + 2)[0]
            target = address + 6 + displacement
            if pointers.get(target) == "pow":
                pow_stub = address
            elif pointers.get(target) == "log10":
                log_stub = address

    def hook(uc, address, _size, _data):
        if address not in (pow_stub, log_stub):
            return
        left = struct.unpack("<d", uc.reg_read(UC_X86_REG_XMM0).to_bytes(16, "little")[:8])[0]
        right = struct.unpack("<d", uc.reg_read(UC_X86_REG_XMM1).to_bytes(16, "little")[:8])[0]
        if address != pow_stub:
            raise RuntimeError("log10 is not on the program path and was not hooked to an OS libm")
        if pow_function is None:
            raise RuntimeError("pass --apple-libm so factory floats use the Apple pow body")
        result = pow_function(left, right)
        uc.reg_write(UC_X86_REG_XMM0, int.from_bytes(struct.pack("<d", result).ljust(16, b"\0"), "little"))
        return_address = struct.unpack("<Q", uc.mem_read(uc.reg_read(UC_X86_REG_RSP), 8))[0]
        uc.reg_write(UC_X86_REG_RSP, uc.reg_read(UC_X86_REG_RSP) + 8)
        uc.reg_write(UC_X86_REG_RIP, return_address)

    def trap(uc, _access, address, _size, _value, _data):
        raise RuntimeError(f"unmapped Mac emulation access at {address:#x}")

    engine.hook_add(UC_HOOK_CODE, hook)
    engine.hook_add(UC_HOOK_MEM_UNMAPPED, trap)

    def call(address, value):
        engine.reg_write(UC_X86_REG_RSP, stack)
        engine.mem_write(stack - 8, struct.pack("<Q", halt))
        engine.reg_write(UC_X86_REG_RSP, stack - 8)
        engine.reg_write(UC_X86_REG_XMM0, int.from_bytes(struct.pack("<f", value).ljust(16, b"\0"), "little"))
        engine.reg_write(UC_X86_REG_MXCSR, 0x1F80)
        engine.emu_start(address, halt, count=10000)
        return engine.reg_read(UC_X86_REG_EAX) & 0xFFFFFFFF

    functions = {
        "scalar": (0x1000301DD, scalar_word),
        "pitch": (0x10003024E, pitch_word),
        "pickup-gain": (0x100030312, gain_word),
        "preset-volume": (0x1000303C1, volume_word),
    }
    compared = {name: 0 for name in functions}
    mismatches = []
    for name, (address, python_function) in functions.items():
        for value in samples[name]:
            original = call(address, value)
            python_value = python_function(value)
            compared[name] += 1
            if original != python_value:
                mismatches.append({"conversion": name, "input": value, "original": original, "python": python_value})
    vx_mismatches = []
    for value in samples["vxfloat"]:
        engine.reg_write(UC_X86_REG_RSP, stack)
        engine.mem_write(stack - 8, struct.pack("<Q", halt))
        engine.reg_write(UC_X86_REG_RSP, stack - 8)
        engine.reg_write(UC_X86_REG_XMM0, int.from_bytes(struct.pack("<f", value).ljust(16, b"\0"), "little"))
        engine.reg_write(UC_X86_REG_MXCSR, 0x1F80)
        engine.emu_start(0x100030114, halt, count=1000)
        # The 64-bit result is in RAX. Read it through the stack return convention
        # by calling a tiny receiver: the function itself returns in RAX.
        from unicorn.x86_const import UC_X86_REG_RAX
        original = engine.reg_read(UC_X86_REG_RAX) & 0xFFFFFFFFFFFFFFFF
        exponent, mantissa = vxfloat(value)
        python_value = exponent | (mantissa << 32)
        compared["vxfloat"] = compared.get("vxfloat", 0) + 1
        if original != python_value:
            vx_mismatches.append({"input": value, "original": original, "python": python_value})
    return {
        "method": "Unicorn x86-64 of the original Mach-O instructions, MXCSR 0x1F80",
        "pow_and_log10": (
            "Factory-float check only. pow is hooked to the Unicorn scalar body of the "
            "supplied Apple libsystem_m when --apple-libm is set. log10 is not on the "
            "program path and is not called. The UI-domain comparison is ui_domain_pow."
        ),
        "libm_stub_inventory": imports,
        "compared_values": compared,
        "mismatches": mismatches + vx_mismatches,
        "log10_stub_present": log_stub is not None,
    }


WINDOWS_FUNCTIONS = {
    "scalar": 0x404A70,
    "pitch": 0x404B10,
    "pickup-gain": 0x404C20,
    "preset-volume": 0x404CF0,
}
WINDOWS_VXFLOAT = 0x4049B0
WINDOWS_SHA256 = "be268d1a7e22ce792e9055152a81bb013edd8047fb87c2236dd4bce057f8a3cd"


def windows_conversions(exe, samples):
    """Emulate the PE32 x87 converters, including the executable's own pow."""
    from unicorn import Uc, UC_ARCH_X86, UC_MODE_32, UC_HOOK_MEM_UNMAPPED
    from unicorn.x86_const import (
        UC_X86_REG_EAX, UC_X86_REG_EDX, UC_X86_REG_ESP, UC_X86_REG_FPCW, UC_X86_REG_MXCSR,
    )

    blob = exe.read_bytes()
    digest = hashlib.sha256(blob).hexdigest()
    if digest != WINDOWS_SHA256:
        raise ValueError("expected the Workbench HD 2.15 Windows executable")
    pe = struct.unpack_from("<I", blob, 0x3C)[0]
    if struct.unpack_from("<H", blob, pe + 4)[0] != 0x14C:
        raise ValueError("expected a PE32 i386 Workbench HD executable")
    image_base = struct.unpack_from("<I", blob, pe + 0x34)[0]
    sections = struct.unpack_from("<H", blob, pe + 6)[0]
    optional = struct.unpack_from("<H", blob, pe + 0x14)[0]
    section_table = pe + 0x18 + optional
    engine = Uc(UC_ARCH_X86, UC_MODE_32)
    for index in range(sections):
        entry = section_table + index * 40
        virtual_size, virtual, raw_size, raw = struct.unpack_from("<IIII", blob, entry + 8)
        mapped = (max(virtual_size, raw_size) + 0xFFF) & ~0xFFF
        engine.mem_map(image_base + virtual, mapped)
        engine.mem_write(image_base + virtual, blob[raw:raw + raw_size])
    halt = 0x30000000
    engine.mem_map(halt, 0x200000)
    stack = halt + 0x10000
    # Startup calls IsProcessorFeaturePresent(10) and stores EAX in both flags.
    # A nonzero pow flag selects SSE pow at 0x4C47C0 when MXCSR and the x87
    # control word match the wrapper's checks. One is the BOOL for SSE2 present.
    # The ftol flag selects cvttsd2si the same way. The image leaves both in
    # the uninitialized tail of .data, so the mapped file bytes are zero until
    # this startup store.
    engine.mem_write(0x525198, struct.pack("<I", 1))
    engine.mem_write(0x5252A0, struct.pack("<I", 1))

    def trap(_uc, _access, address, _size, _value, _data):
        raise RuntimeError(f"unmapped Windows emulation access at {address:#x}")

    engine.hook_add(UC_HOOK_MEM_UNMAPPED, trap)

    def call(address, value):
        bits = struct.unpack("<I", struct.pack("<f", value))[0]
        engine.mem_write(stack, struct.pack("<II", halt, bits))
        engine.reg_write(UC_X86_REG_ESP, stack)
        engine.reg_write(UC_X86_REG_FPCW, 0x027F)
        engine.reg_write(UC_X86_REG_MXCSR, 0x1F80)
        engine.emu_start(address, halt, count=300000)
        return engine.reg_read(UC_X86_REG_EAX) & 0xFFFFFFFF

    compared = {}
    mismatches = []
    for name, address in WINDOWS_FUNCTIONS.items():
        compared[name] = 0
        for value in samples[name]:
            original = call(address, value)
            if name == "pickup-gain":
                python_value = gain_word(value)
            elif name == "preset-volume":
                python_value = volume_word(value)
            elif name == "scalar":
                python_value = scalar_word(value)
            elif name == "pitch":
                python_value = pitch_word(value)
            compared[name] += 1
            if original != python_value:
                mismatches.append({
                    "conversion": name,
                    "input": value,
                    "original": original,
                    "python": python_value,
                })
    vx_compared = 0
    for value in samples["vxfloat"]:
        call(WINDOWS_VXFLOAT, value)
        exponent = engine.reg_read(UC_X86_REG_EAX) & 0xFFFFFFFF
        mantissa = engine.reg_read(UC_X86_REG_EDX) & 0xFFFFFFFF
        python_exponent, python_mantissa = vxfloat(value)
        vx_compared += 1
        if (exponent, mantissa) != (python_exponent, python_mantissa):
            mismatches.append({
                "conversion": "vxfloat",
                "input": value,
                "original": [exponent, mantissa],
                "python": [python_exponent, python_mantissa],
            })
    compared["vxfloat"] = vx_compared
    return {
        "image_sha256": digest,
        "emulated": True,
        "method": (
            "Unicorn i386 of the original PE32 instructions; x87 control word 0x027F; "
            "MXCSR 0x1F80. Startup stores IsProcessorFeaturePresent(10) at 0x525198 "
            "and 0x5252A0. Both flags are set to 1 here, so pow is the SSE body at "
            "0x4C47C0 and the final truncate is cvttsd2si. The fyl2x fallback is the "
            "path taken only when the pow flag is zero; the UI sweep compares it."
        ),
        "entries": {name: f"0x{address:08x}" for name, address in WINDOWS_FUNCTIONS.items()} | {"vxfloat": "0x004049b0"},
        "compared_values": compared,
        "mismatches": mismatches,
    }


def build(archive, bundle_blob, asset_blob, macho_blob):
    if hashlib.sha256(macho_blob).hexdigest() != MAC_SHA256:
        raise ValueError("expected the Workbench HD 2.15 macOS executable")
    segments = macho_segments(macho_blob)
    tables = {name: param_table(macho_blob, segments, address) for name, address in MAC_TABLES.items()}
    for name, entries in tables.items():
        if entries[0]["kind"] != int.from_bytes(name.encode("ascii"), "big"):
            raise ValueError(f"{name} table does not start with its group id")
    eq_raw = image_slice(macho_blob, segments, EQ_ADDRESS, 0xF0)
    eq_words = [struct.unpack_from("<I", eq_raw, index)[0] for index in range(0, 0xF0, 4)]
    models = asset_models(asset_blob)
    presets = bundle_presets(bundle_blob)
    programs, tail = firmware_programs(archive)
    tone_scale = struct.unpack("<f", image_slice(macho_blob, segments, 0x1000E8850, 4))[0]
    tone_bias = struct.unpack("<f", image_slice(macho_blob, segments, 0x1000E8404, 4))[0]
    if (tone_scale, tone_bias) != (255.0, 0.5):
        raise ValueError(f"unexpected tone scale constants {tone_scale}, {tone_bias}")

    mismatches = []
    images = []
    rendered = []
    for index, preset in enumerate(presets):
        image = render_preset(preset, tables, models, eq_words)
        images.append(image)
        body_id = preset["parameters"]["BODY"][0][1]
        rendered.append({
            "index": index,
            "name": preset["name"],
            "body_host_id": f"0x{body_id:08x}",
            "body_name": models[body_id]["name"],
            "pitch_fx_enabled": bool(preset["parameters"]["PIFX"][0][1]),
            "bundle_checksum_word": image.words[-1],
            "host_sum": checksum(image.words),
            "firmware_checksum_word": programs[index][-1],
            "twelve_string_eq_overlay": "body-default-12-eq" in image.source,
            "acoustic_marker": image.words[613],
            "acoustic_selector": image.words[614],
        })
        for word, (got, expected) in enumerate(zip(image.words, programs[index])):
            if got != expected:
                mismatches.append({
                    "program": index,
                    "name": preset["name"],
                    "word": word,
                    "source": image.source[word],
                    "reconstructed": got,
                    "firmware": expected,
                    "pitch_fx_enabled": bool(preset["parameters"]["PIFX"][0][1]),
                })
    overlay_indexes = [row["index"] for row in rendered if row["twelve_string_eq_overlay"]]
    plain_indexes = [row["index"] for row in rendered if not row["twelve_string_eq_overlay"]]
    overlay_sources = images[overlay_indexes[0]].source
    plain_sources = images[plain_indexes[0]].source
    same_sources = all(image.source == images[0].source for image in images)
    same_within_class = (
        all(images[index].source == overlay_sources for index in overlay_indexes)
        and all(images[index].source == plain_sources for index in plain_indexes)
    )
    high = sum(high_bytes(model["payload"]) for model in models.values())
    acoustic = []
    for index, image in enumerate(images):
        if image.words[613] == 0x100001:
            acoustic.append({
                "program": index,
                "selector": image.words[614],
                "marker_source": image.source[613],
                "selector_source": image.source[614],
                "matches_firmware": image.words[613] == programs[index][613] and image.words[614] == programs[index][614],
            })
    tails = []
    bodies = {host_id: asset_words(model["payload"]) for host_id, model in models.items() if len(model["payload"]) == BODY_BYTES}
    for index, words in enumerate(tail):
        chars = []
        for word in words[NAME_WORD:NAME_WORD + 6]:
            chars.extend(word.to_bytes(3, "little")[::-1])
        version = "".join(chr(words[767 + offset] & 0xFF) for offset in range(4))
        closest = None
        for host_id, asset in bodies.items():
            distance = sum((asset[word] & 0xFFFFFF) != words[word] for word in range(PROGRAM_WORDS))
            if closest is None or distance < closest[0]:
                closest = (distance, host_id, models[host_id]["name"])
        tails.append({
            "index": index,
            "name": bytes(chars).decode("ascii").rstrip(),
            "version_chars": version,
            "checksum_matches": checksum(words) == words[-1],
            "body_firmware_code": words[1069],
            "closest_body": closest[2],
            "closest_body_host_id": f"0x{closest[1]:08x}",
            "words_different_from_closest_body": closest[0],
        })
    model_rows = []
    for host_id, model in sorted(models.items()):
        values = asset_words(model["payload"])
        firmware_code = values[0x10B4 // 4] if len(values) == PROGRAM_WORDS else values[0]
        model_rows.append({
            "host_id": f"0x{host_id:08x}",
            "name": model["name"],
            "decoded_bytes": len(model["payload"]),
            "role": "body" if len(model["payload"]) == BODY_BYTES else "pickup",
            "firmware_code": firmware_code & 0xFFFFFF,
            "sha256": hashlib.sha256(model["payload"]).hexdigest(),
            "words_above_24_bits": high_bytes(model["payload"]),
            "version_chars": "".join(chr(values[767 + offset] & 0xFF) for offset in range(4)) if len(values) == PROGRAM_WORDS else "",
            "twelve_string_flag": len(values) == PROGRAM_WORDS and (values[1] & FLAG_12) == FLAG_12,
        })
    disabled_template = {
        680: 0xFF92C6, 681: 0xFFAE15, 682: 0x7F40DA,
        683: 0x7F7777, 684: 0x7F7777, 685: 0x7F7777,
        **{word: 0x599999 for word in range(752, 758)},
        **{word: 0x266666 for word in range(758, 764)},
    }
    catalog_version = {767: 0x64, 768: 0x32, 769: 0x31, 770: 0x31}
    for index, image in enumerate(images):
        substituted = list(image.words)
        for word, value in catalog_version.items():
            substituted[word] = value
        if not rendered[index]["pitch_fx_enabled"]:
            for word, value in disabled_template.items():
                substituted[word] = value
        substituted[-1] = checksum(substituted)
        residual = [word for word, (got, expected) in enumerate(zip(substituted, programs[index])) if got != expected]
        rendered[index]["matches_firmware_after_observed_image_substitutions"] = not residual
        rendered[index]["residual_words_after_substitutions"] = residual
    samples = collect_samples(presets)
    return {
        "tables": {name: [{"type": entry["type"], "patch_word": None if entry["patch_offset"] == 0 and entry["type"] != 2 else entry["patch_offset"] // 4, "conversion_of_previous": FLOAT_KIND.get(entry["kind"])} for entry in entries] for name, entries in tables.items()},
        "mismatches": mismatches,
        "overlay_sources": overlay_sources,
        "plain_sources": plain_sources,
        "plain_indexes": plain_indexes,
        "same_sources": same_sources,
        "same_within_class": same_within_class,
        "high_bytes": high,
        "acoustic": acoustic,
        "models": model_rows,
        "programs": len(programs),
        "rendered": rendered,
        "tails": tails,
        "checksums_match_firmware": [checksum(program) == program[-1] for program in programs],
        "rendered_checksum_matches_syst": [
            image.words[-1] == checksum(image.words) for image in images
        ],
        "samples": samples,
        "eq_sha256": hashlib.sha256(eq_raw).hexdigest(),
    }


def program_words_name(words):
    return words[NAME_WORD:NAME_WORD + 6]


def collect_samples(presets):
    samples = {"scalar": set(), "pitch": set(), "pickup-gain": set(), "preset-volume": set(), "vxfloat": set()}
    # Filled after tables are known by the caller through the rendered conversions.
    # The direct factory values below are the complete set used by the converters.
    for preset in presets:
        for group, values in preset["parameters"].items():
            for index, (kind, value) in values.items():
                if kind == "float":
                    samples["vxfloat"].add(value)
                    samples["scalar"].add(value)
                    if group == "ALTT" or (group == "PIFX" and index < 7):
                        samples["pitch"].add(value)
                    if group in PICKUP_INDEX and index == 4:
                        samples["pickup-gain"].add(value)
                    if group == "BODY" and index == 9:
                        samples["preset-volume"].add(value)
    return {name: sorted(values) for name, values in samples.items()}


DISABLED_TEMPLATE = {
    680: 0xFF92C6, 681: 0xFFAE15, 682: 0x7F40DA,
    683: 0x7F7777, 684: 0x7F7777, 685: 0x7F7777,
    **{word: 0x599999 for word in range(752, 758)},
    **{word: 0x266666 for word in range(758, 764)},
}
CATALOG_VERSION = {767: 0x64, 768: 0x32, 769: 0x31, 770: 0x31}


def difference_cause(item):
    word = item["word"]
    if word == PROGRAM_WORDS - 1:
        return "checksum"
    if word in CATALOG_VERSION and item["firmware"] == CATALOG_VERSION[word]:
        return "catalog-version"
    if (not item["pitch_fx_enabled"] and word in DISABLED_TEMPLATE
            and item["firmware"] == DISABLED_TEMPLATE[word]):
        return "disabled-pitch-template"
    if item["source"] == "body-asset" or str(item["source"]).startswith("body-default"):
        return "stored-body-word"
    return "unclassified"


def firmware_difference_sha256(items):
    """SHA-256 of differing firmware words, ascending index, 3-byte little-endian."""
    payload = bytearray()
    for item in sorted(items, key=lambda row: row["word"]):
        payload += (item["firmware"] & 0xFFFFFF).to_bytes(3, "little")
    return hashlib.sha256(payload).hexdigest()


def reports(result, emulation):
    """Committed JSON has no extracted program words. The private list does."""
    differences = []
    private_differences = []
    by_program = {}
    cause_counts = {}
    for item in result["mismatches"]:
        cause = difference_cause(item)
        cause_counts[cause] = cause_counts.get(cause, 0) + 1
        by_program.setdefault(item["program"], []).append(item)
        row = {
            "program": item["program"],
            "name": item["name"],
            "word": item["word"],
            "y_address": f"Y:0x{0x1117 + item['word']:04X}",
            "host_source": item["source"],
            "cause": cause,
        }
        differences.append(row)
        private_differences.append(row | {
            "host_word": f"0x{item['reconstructed']:06x}",
            "firmware_word": f"0x{item['firmware']:06x}",
        })
    if cause_counts.get("unclassified"):
        raise ValueError(f"unclassified program differences: {cause_counts['unclassified']}")
    exact_host = sum(
        1 for row in result["rendered"]
        if not any(item["program"] == row["index"] for item in result["mismatches"])
    )
    explained = [
        row for row in result["rendered"]
        if row["matches_firmware_after_observed_image_substitutions"]
    ]
    syst_equals_host_sum = sum(row["bundle_checksum_word"] == row["host_sum"] for row in result["rendered"])
    syst_equals_firmware = sum(row["bundle_checksum_word"] == row["firmware_checksum_word"] for row in result["rendered"])
    word_map = {
        "label": "static",
        "program_bytes": PROGRAM_BYTES,
        "program_words": PROGRAM_WORDS,
        "host_procedure": "WB2Preset::UpdatePatchStruct copies one body asset, overlays three pickup assets, then encodes parameters",
        "macho_sha256": MAC_SHA256,
        "asset_sha256": ASSET_SHA256,
        "writer_map_identical_for_all_60_factory_presets": result["same_sources"],
        "writer_maps_agree_within_each_overlay_class": result["same_within_class"],
        "asset_uint32_values_above_24_bits": result["high_bytes"],
        "default_12_string_eq_sha256": result["eq_sha256"],
        "twelve_string_eq_overlay_programs": sum(row["twelve_string_eq_overlay"] for row in result["rendered"]),
        "programs_without_12_string_overlay": result["plain_indexes"],
        "word_ranges_with_12_string_overlay": source_ranges(result["overlay_sources"]),
        "word_ranges_without_12_string_overlay": source_ranges(result["plain_sources"]),
        "parameter_tables": result["tables"],
        "acoustic_marker_word": 613,
        "acoustic_programs": result["acoustic"],
        "models": [
            {key: value for key, value in row.items() if key != "sha256"} | {"payload_sha256": row["sha256"]}
            for row in result["models"]
        ],
    }
    factory = {
        "label": "compared",
        "archive_sha256": "2fef487fa9e16ff0db123d8c7a53ffc8bfdcdf0cf7e100d20f91f305f10f01cf",
        "bundle_sha256": BUNDLE_SHA256,
        "asset_sha256": ASSET_SHA256,
        "factory_programs_compared": result["programs"],
        "exact_under_host_procedure": exact_host,
        "difference_count": len(differences),
        "difference_causes": cause_counts,
        "firmware_checksum_is_sum_of_preceding_words": all(result["checksums_match_firmware"]),
        "bundle_syst_word_equals_host_render_sum": syst_equals_host_sum,
        "bundle_syst_word_equals_firmware_checksum": syst_equals_firmware,
        "programs_matching_after_observed_image_substitutions": len(explained),
        "image_substitutions_are_not_host_writes": True,
        "differing_firmware_words_sha256": {
            "encoding": "per program, ascending word index, each differing firmware word as 3 little-endian bytes; empty input hashes as SHA-256 of no bytes",
            "programs": [
                firmware_difference_sha256(by_program.get(row["index"], []))
                for row in result["rendered"]
            ],
        },
        "programs": [
            {
                "index": row["index"],
                "name": row["name"],
                "body_host_id": row["body_host_id"],
                "body_name": row["body_name"],
                "pitch_fx_enabled": row["pitch_fx_enabled"],
                "twelve_string_eq_overlay": row["twelve_string_eq_overlay"],
                "matches_firmware_after_observed_image_substitutions": row["matches_firmware_after_observed_image_substitutions"],
                "residual_words_after_substitutions": row["residual_words_after_substitutions"],
                "differing_firmware_words_sha256": firmware_difference_sha256(by_program.get(row["index"], [])),
            }
            for row in result["rendered"]
        ],
        "differences": differences,
        "packed_tail_programs": result["tails"],
    }
    conversions = {
        "label": "emulated",
        "quantizer": "clamp to [-1, 1] as float32, multiply by 8388607, add +0.5 or -0.5, truncate toward zero, keep 24 bits",
        "pitch": "divide the float32 by 12, then the quantizer",
        "pickup_gain": "pow(10, x/20) * 0.0625, round to float32, then the quantizer",
        "preset_volume": "pow(10, x/20) * 0.5, round to float32, then the quantizer",
        "vxfloat": "bit repack of the float32; exponent is the IEEE exponent plus one",
        "libm_on_the_program_path": ["pow in pickup gain", "pow in preset volume"],
        "libm_not_on_the_program_path": [
            "log10 in the three inverse converters",
            "pow in GlobalStringLevelToFractionalVXWORD, which is outside the 1,092-word program",
            "sin, cos, sinf and cosf in pickup-widget and carousel UI",
        ],
        "macos": {
            "method": emulation["method"],
            "pow": emulation["pow_and_log10"],
            "libm_stub_inventory": emulation["libm_stub_inventory"],
            "factory_float_compared_values": emulation["compared_values"],
            "factory_float_mismatch_count": len(emulation["mismatches"]),
        },
        "windows": emulation.get("windows"),
        "ui_domain_pow": emulation.get("ui_domain_pow"),
    }
    private = {
        "label": "private",
        "note": "Extracted 24-bit host and firmware words. Not committed.",
        "differing_firmware_words_sha256": factory["differing_firmware_words_sha256"],
        "differences": private_differences,
    }
    return {
        "jtv-math-word-map.json": word_map,
        "jtv-math-factory.json": factory,
        "jtv-math-conversions.json": conversions,
    }, private


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("archive", type=Path)
    parser.add_argument("factory_bundle", type=Path)
    parser.add_argument("assets", type=Path)
    parser.add_argument("macho", type=Path)
    parser.add_argument("--windows-exe", type=Path)
    parser.add_argument("--apple-libm", type=Path)
    parser.add_argument("--write-dir", type=Path)
    parser.add_argument("--check-dir", type=Path)
    parser.add_argument("--private-dir", type=Path)
    args = parser.parse_args()
    try:
        macho_blob = args.macho.read_bytes()
        result = build(
            args.archive.read_bytes(),
            args.factory_bundle.read_bytes(),
            args.assets.read_bytes(),
            macho_blob,
        )
        apple_pow = None
        if args.apple_libm:
            import jtv_os_math
            apple_text = args.apple_libm.read_bytes()
            digest = hashlib.sha256(apple_text).hexdigest()
            if digest != jtv_os_math.APPLE_TEXT_SHA256:
                raise ValueError("Apple libsystem_m text does not match the pinned SHA-256")
            apple_pow = jtv_os_math.AppleScalarPow(apple_text)
            if args.windows_exe:
                emulation_ui = jtv_os_math.compare_os_math(macho_blob, args.windows_exe, apple_text)
            else:
                emulation_ui = None
        else:
            emulation_ui = None
        emulation = emulate_mac_conversions(macho_blob, result["samples"], apple_pow)
        emulation["ui_domain_pow"] = emulation_ui
        if args.windows_exe:
            emulation["windows"] = windows_conversions(args.windows_exe, result["samples"])
        documents, private = reports(result, emulation)
        factory = documents["jtv-math-factory.json"]
        if args.private_dir:
            args.private_dir.mkdir(parents=True, exist_ok=True)
            (args.private_dir / "jtv-math-factory-words.json").write_text(
                json.dumps(private, indent=2) + "\n"
            )
        if args.check_dir:
            for name, document in documents.items():
                encoded = json.dumps(document, indent=2) + "\n"
                path = args.check_dir / name
                if path.read_text() != encoded:
                    raise ValueError(f"report differs from {path}")
            print(
                f"PASS host-exact={factory['exact_under_host_procedure']} "
                f"after-substitutions={factory['programs_matching_after_observed_image_substitutions']} "
                f"differences={factory['difference_count']}"
            )
        elif args.write_dir:
            args.write_dir.mkdir(parents=True, exist_ok=True)
            for name, document in documents.items():
                (args.write_dir / name).write_text(json.dumps(document, indent=2) + "\n")
            print(
                f"wrote {args.write_dir} host-exact={factory['exact_under_host_procedure']} "
                f"after-substitutions={factory['programs_matching_after_observed_image_substitutions']} "
                f"causes={factory['difference_causes']}"
            )
        else:
            windows = emulation.get("windows") or {}
            print(json.dumps({
                "host_exact": factory["exact_under_host_procedure"],
                "differences": factory["difference_count"],
                "causes": factory["difference_causes"],
                "after_substitutions": factory["programs_matching_after_observed_image_substitutions"],
                "syst_equals_host_sum": factory["bundle_syst_word_equals_host_render_sum"],
                "syst_equals_firmware": factory["bundle_syst_word_equals_firmware_checksum"],
                "eq_overlays": documents["jtv-math-word-map.json"]["twelve_string_eq_overlay_programs"],
                "acoustic": len(result["acoustic"]),
                "mac_mismatches": len(emulation["mismatches"]),
                "windows_mismatches": len(windows.get("mismatches", [])),
                "windows_compared": windows.get("compared_values"),
                "tails": result["tails"],
            }, indent=2))
    except (KeyError, OSError, ValueError, RuntimeError) as error:
        parser.exit(1, f"{parser.prog}: {error}\n")


if __name__ == "__main__":
    main()
