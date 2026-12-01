"""Original pow for the Workbench HD pickup-gain and preset-volume grids.

The Mac converter is the Workbench HD 2.15 Mach-O. Its pow stub is hooked, in
turn, to an x86-64 Apple libsystem_m, to the host glibc, and to Rust libm.
The Windows converter is the PE32 image, using the SSE pow selected when
IsProcessorFeaturePresent(10) returns true. Nothing here opens a device.
"""

import ctypes
import struct

from unicorn import Uc, UC_ARCH_X86, UC_MODE_32, UC_MODE_64, UC_HOOK_CODE, UC_HOOK_MEM_UNMAPPED
from unicorn.x86_const import (
    UC_X86_REG_EAX, UC_X86_REG_ECX, UC_X86_REG_ESP, UC_X86_REG_FPCW, UC_X86_REG_MXCSR,
    UC_X86_REG_R8, UC_X86_REG_RAX, UC_X86_REG_RDI, UC_X86_REG_RDX, UC_X86_REG_RIP,
    UC_X86_REG_RSI, UC_X86_REG_RSP, UC_X86_REG_XMM0,
)

APPLE_TEXT_SHA256 = "782b42c65919bc3b3de7878ad50ba5ea4a718378ade8efabe93f3b19c2ed2b72"
APPLE_BASE = 0x7FFE1E566000
APPLE_RESOLVER = 0x2624
APPLE_POW_FMA = 0x15EA0
APPLE_POW_SCALAR = 0x16350
APPLE_COMM_PAGE = 0x7FFFFFE00000
APPLE_COMM_BYTE = 0x23
APPLE_COMM_BIT = 0x10
PICKUP_WIDGET = (-180, 60, -18.0, 6.0)
VOLUME_WIDGET = (-200, 60, -20.0, 6.0)
MAC_LINEAR = 0x1000BC568
MAC_GAIN = 0x100030312
MAC_VOLUME = 0x1000303C1
MAC_POW_POINTER = 0x100139FC0
WIN_GAIN = 0x404C20
WIN_VOLUME = 0x404CF0
WIN_POW_FLAG = 0x525198
WIN_FTOL_FLAG = 0x5252A0
RUST_POW = 6
RUST_LIBRARY = (
    "/home/grbrum/Documents/Code/VariaxWorkbench/.tools/rust-math-reference/"
    "target/release/libvariax_math_research.so"
)


def _xmm(value, single=False):
    packed = struct.pack("<f", value) if single else struct.pack("<d", value)
    return int.from_bytes(packed.ljust(16, b"\0"), "little")


def _read_f64(engine, index):
    raw = engine.reg_read(UC_X86_REG_XMM0 + index).to_bytes(16, "little")[:8]
    return struct.unpack("<d", raw)[0]


def _write_f64(engine, index, value):
    engine.reg_write(UC_X86_REG_XMM0 + index, _xmm(value))


def _bits(value):
    return struct.pack("<d", value)


class AppleScalarPow:
    """Unicorn of libsystem_m pow at text+0x16350, the resolver's clear-bit body."""

    def __init__(self, text):
        self.engine = Uc(UC_ARCH_X86, UC_MODE_64)
        mapped = (len(text) + 0xFFF) & ~0xFFF
        self.engine.mem_map(APPLE_BASE, mapped)
        self.engine.mem_write(APPLE_BASE, text)
        self.engine.mem_map(APPLE_COMM_PAGE, 0x1000)
        self.halt = 0x300000000
        self.engine.mem_map(self.halt, 0x200000)
        self.stack = self.halt + 0x10000
        self.engine.hook_add(UC_HOOK_MEM_UNMAPPED, self._trap)
        self._call(APPLE_BASE + APPLE_RESOLVER)
        entry = self.engine.reg_read(UC_X86_REG_RAX) - APPLE_BASE
        if entry != APPLE_POW_SCALAR:
            raise RuntimeError(f"clear comm-page bit resolved pow to {entry:#x}")
        self.entry = APPLE_BASE + APPLE_POW_SCALAR

    def _trap(self, _uc, _access, address, _size, _value, _data):
        raise RuntimeError(f"unmapped Apple pow access at {address:#x}")

    def _call(self, address):
        self.engine.reg_write(UC_X86_REG_RSP, self.stack - 8)
        self.engine.mem_write(self.stack - 8, struct.pack("<Q", self.halt))
        self.engine.reg_write(UC_X86_REG_MXCSR, 0x1F80)
        self.engine.emu_start(address, self.halt, count=5_000_000)

    def __call__(self, base, exponent):
        self.engine.reg_write(UC_X86_REG_RSP, self.stack - 8)
        self.engine.mem_write(self.stack - 8, struct.pack("<Q", self.halt))
        _write_f64(self.engine, 0, base)
        _write_f64(self.engine, 1, exponent)
        self.engine.reg_write(UC_X86_REG_MXCSR, 0x1F80)
        self.engine.emu_start(self.entry, self.halt, count=5_000_000)
        return _read_f64(self.engine, 0)


class AppleNativePow:
    """Run one original libsystem_m pow body on this x86-64 CPU.

    Unicorn 2.1.4 rejects the FMA body's vfma/vfmsub instructions. Mapping the
    extracted text at its original address and calling that entry executes
    those original bytes. The scalar body is also available here so the Unicorn
    result can be checked against the same bytes.
    """

    def __init__(self, text):
        libc = ctypes.CDLL(None)
        size = (len(text) + 0xFFF) & ~0xFFF
        libc.mmap.restype = ctypes.c_void_p
        libc.mmap.argtypes = [
            ctypes.c_void_p, ctypes.c_size_t, ctypes.c_int, ctypes.c_int, ctypes.c_int, ctypes.c_long,
        ]
        libc.mprotect.argtypes = [ctypes.c_void_p, ctypes.c_size_t, ctypes.c_int]
        prot_read, prot_write, prot_exec = 1, 2, 4
        flags = 0x02 | 0x20 | 0x10  # PRIVATE, ANONYMOUS, FIXED
        mapped = libc.mmap(APPLE_BASE, size, prot_read | prot_write, flags, -1, 0)
        if mapped != APPLE_BASE:
            raise RuntimeError(f"could not map Apple libsystem_m at {APPLE_BASE:#x}")
        ctypes.memmove(APPLE_BASE, text, len(text))
        if libc.mprotect(APPLE_BASE, size, prot_read | prot_exec) != 0:
            raise RuntimeError("could not make the Apple libsystem_m text executable")
        prototype = ctypes.CFUNCTYPE(ctypes.c_double, ctypes.c_double, ctypes.c_double)
        self.scalar = prototype(APPLE_BASE + APPLE_POW_SCALAR)
        self.fma = prototype(APPLE_BASE + APPLE_POW_FMA)

    def scalar_pow(self, base, exponent):
        return self.scalar(base, exponent)

    def fma_pow(self, base, exponent):
        return self.fma(base, exponent)


class MachConverter:
    """Workbench HD gain and volume, with a replaceable pow(base, exponent)."""

    def __init__(self, blob, pow_function):
        from map_jtv_program_math import macho_segments

        self.pow_function = pow_function
        self.calls = []
        self.engine = Uc(UC_ARCH_X86, UC_MODE_64)
        for virtual, virtual_size, file_offset, file_size in macho_segments(blob):
            if file_size == 0 or virtual == 0:
                continue
            mapped = (virtual_size + 0xFFF) & ~0xFFF
            self.engine.mem_map(virtual, mapped)
            self.engine.mem_write(virtual, blob[file_offset:file_offset + file_size])
        self.halt = 0x200000000
        self.engine.mem_map(self.halt, 0x200000)
        self.stack = self.halt + 0x10000
        self.pow_stub = self._find_pow_stub(blob)
        self.engine.hook_add(UC_HOOK_CODE, self._pow)
        self.engine.hook_add(UC_HOOK_MEM_UNMAPPED, self._trap)

    def _trap(self, _uc, _access, address, _size, _value, _data):
        raise RuntimeError(f"unmapped Mach-O access at {address:#x}")

    def _find_pow_stub(self, blob):
        from map_jtv_program_math import macho_segments

        for virtual, _virtual_size, file_offset, file_size in macho_segments(blob):
            window = blob[file_offset:file_offset + file_size]
            for relative in range(len(window) - 6):
                if window[relative:relative + 2] != b"\xff\x25":
                    continue
                address = virtual + relative
                displacement = struct.unpack_from("<i", window, relative + 2)[0]
                if address + 6 + displacement == MAC_POW_POINTER:
                    return address
        raise ValueError("Workbench HD pow stub was not found")

    def _pow(self, uc, address, _size, _data):
        if address != self.pow_stub:
            return
        base = _read_f64(uc, 0)
        exponent = _read_f64(uc, 1)
        self.calls.append((base, exponent))
        _write_f64(uc, 0, self.pow_function(base, exponent))
        return_address = struct.unpack("<Q", uc.mem_read(uc.reg_read(UC_X86_REG_RSP), 8))[0]
        uc.reg_write(UC_X86_REG_RSP, uc.reg_read(UC_X86_REG_RSP) + 8)
        uc.reg_write(UC_X86_REG_RIP, return_address)

    def linear(self, widget, widget_min, widget_max, param_min, param_max):
        scratch = self.halt + 0x8000
        self.engine.mem_write(scratch, struct.pack("<if", widget, 0.0))
        self.engine.reg_write(UC_X86_REG_RSP, self.stack - 8)
        self.engine.mem_write(self.stack - 8, struct.pack("<Q", self.halt))
        self.engine.reg_write(UC_X86_REG_RDI, 1)
        self.engine.reg_write(UC_X86_REG_RSI, scratch)
        self.engine.reg_write(UC_X86_REG_RDX, scratch + 4)
        self.engine.reg_write(UC_X86_REG_XMM0, _xmm(param_min, single=True))
        self.engine.reg_write(UC_X86_REG_XMM0 + 1, _xmm(param_max, single=True))
        self.engine.reg_write(UC_X86_REG_ECX, widget_min & 0xFFFFFFFF)
        self.engine.reg_write(UC_X86_REG_R8, widget_max & 0xFFFFFFFF)
        self.engine.reg_write(UC_X86_REG_MXCSR, 0x1F80)
        self.engine.emu_start(MAC_LINEAR, self.halt, count=1000)
        return struct.unpack("<f", bytes(self.engine.mem_read(scratch + 4, 4)))[0]

    def word(self, address, value):
        self.engine.reg_write(UC_X86_REG_RSP, self.stack - 8)
        self.engine.mem_write(self.stack - 8, struct.pack("<Q", self.halt))
        self.engine.reg_write(UC_X86_REG_XMM0, _xmm(value, single=True))
        self.engine.reg_write(UC_X86_REG_MXCSR, 0x1F80)
        self.engine.emu_start(address, self.halt, count=20000)
        return self.engine.reg_read(UC_X86_REG_EAX) & 0xFFFFFF


class WindowsPow:
    """PE32 gain and volume. flag 1 is the SSE pow; flag 0 is the fyl2x fallback."""

    def __init__(self, exe, flag):
        image = exe.read_bytes() if hasattr(exe, "read_bytes") else exe
        pe = struct.unpack_from("<I", image, 0x3C)[0]
        image_base = struct.unpack_from("<I", image, pe + 0x34)[0]
        sections = struct.unpack_from("<H", image, pe + 6)[0]
        optional = struct.unpack_from("<H", image, pe + 0x14)[0]
        section_table = pe + 0x18 + optional
        self.engine = Uc(UC_ARCH_X86, UC_MODE_32)
        for index in range(sections):
            entry = section_table + index * 40
            virtual_size, virtual, raw_size, raw = struct.unpack_from("<IIII", image, entry + 8)
            mapped = (max(virtual_size, raw_size) + 0xFFF) & ~0xFFF
            self.engine.mem_map(image_base + virtual, mapped)
            self.engine.mem_write(image_base + virtual, image[raw:raw + raw_size])
        self.engine.mem_write(WIN_POW_FLAG, struct.pack("<I", flag))
        self.engine.mem_write(WIN_FTOL_FLAG, struct.pack("<I", 1))
        self.halt = 0x30000000
        self.engine.mem_map(self.halt, 0x200000)
        self.stack = self.halt + 0x10000
        self.engine.hook_add(UC_HOOK_MEM_UNMAPPED, self._trap)

    def _trap(self, _uc, _access, address, _size, _value, _data):
        raise RuntimeError(f"unmapped Windows access at {address:#x}")

    def word(self, address, value):
        bits = struct.unpack("<I", struct.pack("<f", value))[0]
        self.engine.mem_write(self.stack, struct.pack("<II", self.halt, bits))
        self.engine.reg_write(UC_X86_REG_ESP, self.stack)
        self.engine.reg_write(UC_X86_REG_FPCW, 0x027F)
        self.engine.reg_write(UC_X86_REG_MXCSR, 0x1F80)
        self.engine.emu_start(address, self.halt, count=2_000_000)
        return self.engine.reg_read(UC_X86_REG_EAX) & 0xFFFFFF


def ui_inputs(converter):
    """Every integer widget step LinearCurve can feed to gain and volume."""
    pickup = []
    volume = []
    wmin, wmax, pmin, pmax = PICKUP_WIDGET
    for widget in range(wmin, wmax + 1):
        pickup.append(converter.linear(widget, wmin, wmax, pmin, pmax))
    wmin, wmax, pmin, pmax = VOLUME_WIDGET
    for widget in range(wmin, wmax + 1):
        volume.append(converter.linear(widget, wmin, wmax, pmin, pmax))
    if (pickup[0], pickup[-1]) != (-18.0, 6.0) or (volume[0], volume[-1]) != (-20.0, 6.0):
        raise RuntimeError("LinearCurve endpoints are not the widget limits")
    return {"pickup-gain": pickup, "preset-volume": volume}


def _words(converter, inputs):
    return {
        "pickup-gain": [converter.word(MAC_GAIN, value) for value in inputs["pickup-gain"]],
        "preset-volume": [converter.word(MAC_VOLUME, value) for value in inputs["preset-volume"]],
    }


def compare_os_math(macho_blob, windows_exe, apple_text):
    """24-bit gain and volume words for every UI input, one column per pow."""
    glibc = ctypes.CDLL(None)
    glibc.pow.argtypes = [ctypes.c_double, ctypes.c_double]
    glibc.pow.restype = ctypes.c_double
    rust = ctypes.CDLL(RUST_LIBRARY)
    rust.audit_rust_math.argtypes = [ctypes.c_int32, ctypes.c_double, ctypes.c_double, ctypes.c_int32]
    rust.audit_rust_math.restype = ctypes.c_double

    def rust_pow(base, exponent):
        return rust.audit_rust_math(RUST_POW, base, exponent, 0)

    grid = MachConverter(macho_blob, glibc.pow)
    inputs = ui_inputs(grid)
    mac_words = _words(grid, inputs)
    pairs = list(grid.calls)
    if len(pairs) != sum(len(values) for values in inputs.values()):
        raise RuntimeError("each UI input should call pow once")
    unicorn_scalar = AppleScalarPow(apple_text)
    native = AppleNativePow(apple_text)

    def differing(function):
        return sum(
            _bits(function(base, exponent)) != _bits(glibc.pow(base, exponent))
            for base, exponent in pairs
        )

    windows_sse = WindowsPow(windows_exe, 1)
    windows_fyl2x = WindowsPow(windows_exe, 0)
    sse_words = {
        "pickup-gain": [windows_sse.word(WIN_GAIN, value) for value in inputs["pickup-gain"]],
        "preset-volume": [windows_sse.word(WIN_VOLUME, value) for value in inputs["preset-volume"]],
    }
    fyl2x_words = {
        "pickup-gain": [windows_fyl2x.word(WIN_GAIN, value) for value in inputs["pickup-gain"]],
        "preset-volume": [windows_fyl2x.word(WIN_VOLUME, value) for value in inputs["preset-volume"]],
    }

    def word_gaps(left, right):
        return sum(a != b for name in left for a, b in zip(left[name], right[name]))

    functions = {
        "apple_unicorn_scalar": unicorn_scalar,
        "apple_native_scalar": native.scalar_pow,
        "apple_native_fma": native.fma_pow,
        "rust_libm_0_2_16": rust_pow,
        "glibc": glibc.pow,
    }
    double_gaps = {name: differing(function) for name, function in functions.items()}
    word_gaps_against_glibc = {"glibc": 0}
    for name, function in functions.items():
        if name == "glibc" or double_gaps[name] == 0:
            word_gaps_against_glibc[name] = 0
            continue
        column = _words(MachConverter(macho_blob, function), inputs)
        word_gaps_against_glibc[name] = word_gaps(mac_words, column)
    return {
        "label": "emulated",
        "inputs": {name: len(values) for name, values in inputs.items()},
        "pow_calls": len(pairs),
        "pickup_widget": {"min": -180, "max": 60, "param_min": -18.0, "param_max": 6.0},
        "volume_widget": {"min": -200, "max": 60, "param_min": -20.0, "param_max": 6.0},
        "curve": "XGWidget::LinearCurve forward path at 0x1000bc568, divss of the integer widget span",
        "apple_text_sha256": APPLE_TEXT_SHA256,
        "apple_source": (
            "macOS 27.2.1 build 26B131 Rosetta dyld_shared_cache_x86_64.06 "
            "__TEXT of /usr/lib/system/libsystem_m.dylib, unslid 0x7ffe1e566000. "
            "This is not a Mac OS X 10.8 libsystem. No 10.8-era x86-64 libsystem was local. "
            "The Workbench 1.75 Apple 88.3.9 image is an i386 slice and the wrong ABI."
        ),
        "apple_resolver": (
            "The resolver tests bit 0x10 of the byte at comm-page 0x7fffffe00023. "
            "Clear selects text+0x16350. Set selects the FMA body at text+0x15ea0."
        ),
        "apple_scalar_method": "Unicorn of the original instructions at text+0x16350",
        "apple_fma_method": (
            "The original FMA body was executed by mapping those bytes at 0x7ffe1e566000 "
            "and calling text+0x15ea0. Unicorn 2.1.4 rejects its vfma and vfmsub instructions, "
            "so that body was not emulated in Unicorn."
        ),
        "windows_sse_method": (
            "Unicorn of the original PE32 instructions. Startup calls "
            "IsProcessorFeaturePresent(10) and stores EAX at 0x525198. Nonzero selects "
            "SSE pow at 0x4C47C0 when MXCSR masked with 0x7F80 is 0x1F80 and the x87 "
            "control word's low 7 bits are 0x7F. The flag was set to 1. The ftol flag "
            "at 0x5252A0 was set to 1 by the same feature, selecting cvttsd2si."
        ),
        "windows_fyl2x_method": "The same converters with the pow flag left zero",
        "linux_method": "glibc pow, hooked into the Mach-O gain and volume converters",
        "rust_method": (
            "libm crate 0.2.16 f64 pow with force-soft-floats, audit_rust_math operation 6"
        ),
        "double_mismatches_against_glibc": double_gaps,
        "mach_o_24bit_mismatches_against_glibc_column": word_gaps_against_glibc,
        "windows_sse_24bit_mismatches_against_mach_o": word_gaps(mac_words, sse_words),
        "windows_fyl2x_24bit_mismatches_against_sse": word_gaps(sse_words, fyl2x_words),
        "rust_result_that_matches": (
            "libm 0.2.16 f64 pow (force-soft-floats)"
            if word_gaps_against_glibc.get("rust_libm_0_2_16", 1) == 0
            and word_gaps_against_glibc.get("apple_unicorn_scalar", 1) == 0
            and word_gaps_against_glibc.get("apple_native_fma", 1) == 0
            and word_gaps(mac_words, sse_words) == 0
            and word_gaps(sse_words, fyl2x_words) == 0
            else None
        ),
    }
