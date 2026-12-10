"""Compare full original patcher projections with synthetic file fixtures only.

Usage: python3 scripts/verify_podxt_full_patcher.py JAVA LOCAL_JAR
"""
import os
import subprocess
import sys
import tempfile
from pathlib import Path
from verify_podxt_legacy_repair import chunk, fixture

ROOT = Path(__file__).resolve().parents[1]


def with_metadata(raw, creator, version):
    fields = b""
    for tag, value in [(b"IAPP", creator), (b"IAPV", version)]:
        if value is not None:
            fields += chunk(tag, value.encode("utf-16-be"))
    raw += chunk(b"LIST", b"UNFO" + fields)
    return raw[:4] + (len(raw) - 8).to_bytes(4, "big") + raw[8:]


def main():
    java, jar = map(Path, sys.argv[1:])
    cases = [("no-container", fixture()), ("empty-container", with_metadata(fixture(), None, None))]
    for creator in ("Line 6 Edit", "Other", "Line 6 Monkey"):
        for version in ("2.09.08", "2.09.09", "2.09.17", "2.09.18", "2.10.00", "2.10.02", "2.12.11", "2.12.12", "3.06.00"):
            cases.append((creator + "-" + version, with_metadata(fixture(), creator, version)))
    cases.append(("duplicate-containers", with_metadata(with_metadata(fixture(), "Line 6 Edit", "3.06.00"), "Other", "2.09.08")))
    duplicate = chunk(b"IAPP", "Line 6 Edit".encode("utf-16-be")) + chunk(b"IAPP", "Other".encode("utf-16-be")) + chunk(b"IAPV", "2.09.08".encode("utf-16-be"))
    raw = fixture() + chunk(b"LIST", b"UNFO" + duplicate)
    cases.append(("duplicate-tags", raw[:4] + (len(raw) - 8).to_bytes(4, "big") + raw[8:]))
    for version in ("999999999999.99.99", "2.1.2x", "2.09.18𝄞", "garbage"):
        cases.append(("unusual-" + version, with_metadata(fixture(), "Line 6 Edit", version)))
    with tempfile.TemporaryDirectory(prefix="podxt-patcher-") as directory:
        source = Path(directory) / "synthetic.l6t"
        for name, raw in cases:
            source.write_bytes(raw)
            result = subprocess.run([str(java), "-Djava.awt.headless=true", "-cp", str(jar), str(ROOT / "scripts/VerifyPodxtFullPatcher.java"), str(source)], capture_output=True, text=True, check=True)
            java_dump = [line for line in result.stdout.splitlines() if line.startswith(("MODEL ", "PARM "))]
            env = os.environ.copy()
            env["PODXT_NORMALIZATION_FIXTURE"] = str(source)
            env["PODXT_PATCHER_ORACLE"] = "1"
            rust = subprocess.run(["cargo", "test", "--offline", "--all-features", "--lib", "emit_synthetic_normalization_projection", "--", "--nocapture"], cwd=ROOT, env=env, capture_output=True, text=True, check=True)
            rust_dump = [line.split("PROJECTION ", 1)[1] for line in rust.stdout.splitlines() if "PROJECTION " in line]
            assert rust_dump and sorted(java_dump) == sorted(rust_dump), (name, sorted(set(java_dump)-set(rust_dump)), sorted(set(rust_dump)-set(java_dump)))
        for name, raw, target in [(name, raw, target) for name, raw in cases for target in ("live", "bass")]:
            payload = bytearray(raw)
            if target == "live":
                pinf = payload.index(b"PINF")
                payload[pinf + 12:pinf + 16] = (0x3000A).to_bytes(4, "big")
            source.write_bytes(payload)
            name = target + "-" + name
            java_saved = Path(directory) / "java-saved.l6t"
            rust_saved = Path(directory) / "rust-saved.l6t"
            java_result = subprocess.run([str(java), "-Djava.awt.headless=true", "-cp", str(jar), str(ROOT / "scripts/VerifyPodxtFullPatcher.java"), str(source), "--save" if target == "live" else "--bass-save", str(java_saved)], capture_output=True, text=True, check=True)
            java_dump = [line for line in java_result.stdout.splitlines() if line.startswith(("MODEL ", "PARM "))]
            java_creator = next(line.replace("CREATOR_AFTER ", "CREATOR ") for line in java_result.stdout.splitlines() if line.startswith("CREATOR_AFTER "))
            env = os.environ.copy()
            env["PODXT_NORMALIZATION_FIXTURE"] = str(source)
            env["PODXT_IMPORT_ORACLE"] = "1"
            env["PODXT_PATCHER_OUTPUT"] = str(rust_saved)
            rust = subprocess.run(["cargo", "test", "--offline", "--all-features", "--lib", "emit_synthetic_normalization_projection", "--", "--nocapture"], cwd=ROOT, env=env, capture_output=True, text=True, check=True)
            rust_dump = [line.split("PROJECTION ", 1)[1] for line in rust.stdout.splitlines() if "PROJECTION " in line]
            assert sorted(java_dump + [java_creator]) == sorted(rust_dump), (name, "Rust import", sorted(set(java_dump + [java_creator])-set(rust_dump)), sorted(set(rust_dump)-set(java_dump + [java_creator])))
            reread = subprocess.run([str(java), "-Djava.awt.headless=true", "-cp", str(jar), str(ROOT / "scripts/VerifyPodxtFullPatcher.java"), str(rust_saved), "--read"], capture_output=True, text=True, check=True)
            reread_dump = [line for line in reread.stdout.splitlines() if line.startswith(("MODEL ", "PARM "))]
            reread_creator = next(line.replace("CREATOR_AFTER ", "CREATOR ") for line in reread.stdout.splitlines() if line.startswith("CREATOR_AFTER "))
            assert sorted(java_dump + [java_creator]) == sorted(reread_dump + [reread_creator]), (name, "Java reopens Rust")
            env.pop("PODXT_IMPORT_ORACLE")
            env.pop("PODXT_PATCHER_OUTPUT")
            env["PODXT_READ_ORACLE"] = "1"
            env["PODXT_NORMALIZATION_FIXTURE"] = str(java_saved)
            reread = subprocess.run(["cargo", "test", "--offline", "--all-features", "--lib", "emit_synthetic_normalization_projection", "--", "--nocapture"], cwd=ROOT, env=env, capture_output=True, text=True, check=True)
            reread_dump = [line.split("PROJECTION ", 1)[1] for line in reread.stdout.splitlines() if "PROJECTION " in line]
            assert sorted(java_dump + [java_creator]) == sorted(reread_dump), (name, "Rust reopens Java", sorted(set(java_dump + [java_creator])-set(reread_dump)), sorted(set(reread_dump)-set(java_dump + [java_creator])))
    print(f"PASS full patcher projections and cross-reader saves: {len(cases)} creator/version cases on Live and Bass targets")


if __name__ == "__main__":
    main()
