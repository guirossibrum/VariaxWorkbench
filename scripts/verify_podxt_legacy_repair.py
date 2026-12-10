"""Compare synthetic legacy repair projections with Line 6 Edit 3.06.

Usage: python3 scripts/verify_podxt_legacy_repair.py JAVA LOCAL_JAR
The fixture and oracle output are synthetic; no devices or vendor files are written.
"""
import struct
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]


def word(value):
    return struct.pack(">I", value)


def chunk(tag, data):
    return tag + word(len(data)) + data + bytes(len(data) % 2)


def model(slot, parameters):
    head = chunk(b"MINF", word(0) + word(slot) + bytes(4))
    records = b"".join(chunk(b"PARM", word(0x3F000000 | i) + word(t) + word(v)) for i, t, v in parameters)
    return chunk(b"LIST", b"MODL" + head + records)


def fixture():
    info = word(1) + word(0x3000B) + b"\0A" + bytes(62) + word(0x3000000) + word(0)
    models = [
        model(0x10000, [(0x20000A, 1, 0x3F000000), (0x200008, 0, 42), (0x200019, 0, 99)]),
        model(0x20000, [(0, 1, 0x3E800000), (1, 0, 12)]),
        model(0x50005, [(0x100000, 1, 0x3E800000), (0x100001, 1, 0x3F400000)]),
    ]
    return chunk(b"FORM", b"L6PA" + chunk(b"PINF", info) + chunk(b"LIST", b"PATC" + b"".join(models)))


def main():
    java, jar = map(Path, sys.argv[1:])
    cases = [
        ("FixVariaxParams_L6E_Pre_2_10_2", ["10000:20000a"], "10000:20000a 0 00000040\n"),
        ("FixOldBPxt", ["10000:200008", "10000:200019"], "10000:200008 absent\n10000:200019 0 0000002a\n"),
        ("FixSharcToneNoiseGate_L6E_Pre_2_09_09", ["20000:0", "20000:1", "20000:3"], "20000:0 1 c2900000\n20000:1 absent\n20000:3 0 0000000c\n"),
        ("FixSharcToneReverb_L6E_Pre_2_12_12", ["50005:100000", "50005:100001"], "50005:100000 1 3f400000\n50005:100001 1 3e800000\n"),
    ]
    with tempfile.TemporaryDirectory(prefix="podxt-legacy-") as directory:
        source = Path(directory) / "synthetic.l6t"
        source.write_bytes(fixture())
        for method, fields, expected in cases:
            result = subprocess.run([str(java), "-Djava.awt.headless=true", "-cp", str(jar), str(ROOT / "scripts/VerifyPodxtLegacyRepair.java"), str(source), method, *fields], check=True, text=True, capture_output=True)
            assert result.stdout == expected, (method, result.stdout, expected)
            print(f"PASS {method}: synthetic parameter projection")


if __name__ == "__main__":
    main()
