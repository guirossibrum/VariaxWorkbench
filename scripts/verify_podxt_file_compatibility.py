"""Compare the admitted PODxt file paths with the original Java readers.

Pass a built app, a JDK executable, and a local Line 6 Edit 3.06 JAR. All
files are synthetic and temporary. No device API, native driver or UI is used.
"""
import argparse
import os
from pathlib import Path
import subprocess
import tempfile
from verify_bundle_matrix import augment, chunk

ROOT = Path(__file__).resolve().parents[1]


def run(*args, cwd=None, env=None):
    result = subprocess.run([str(arg) for arg in args], cwd=cwd, env=env, text=True, capture_output=True)
    if result.returncode:
        raise AssertionError(f"{args}: {result.stderr}")
    return result.stdout


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("binary", type=Path)
    parser.add_argument("java", type=Path)
    parser.add_argument("jar", type=Path)
    args = parser.parse_args()
    binary = args.binary.resolve()
    java = [args.java.resolve(), "-Djava.awt.headless=true", "-cp", args.jar.resolve()]
    preset = ROOT / "scripts/InspectPreset.java"
    compatibility = ROOT / "scripts/PodxtCompatibility.java"
    bundle = ROOT / "scripts/InspectBundle.java"
    with tempfile.TemporaryDirectory(prefix="podxt-file-matrix-") as temporary:
        root = Path(temporary)
        env = os.environ.copy()
        env.update({"XDG_DATA_HOME": str(root / "data"), "XDG_CONFIG_HOME": str(root / "config"), "XDG_CACHE_HOME": str(root / "cache")})
        tone = root / "source.l6t"
        run(binary, "podxt", "new-tone", tone, "Matrix Tone", env=env)
        raw = tone.read_bytes() + chunk(b"XTRA", b"unknown-data")
        tone.write_bytes(raw[:4] + (len(raw) - 8).to_bytes(4, "big") + raw[8:])
        base_preset = run(*java, preset, tone)
        assert "name\tMatrix Tone\n" in base_preset and "device\t0003000a\n" in base_preset
        assert run(*java, compatibility, tone).strip() == "2"
        for fixed in (False, True):
            original = root / ("fixed-source.vwb" if fixed else "collection-source.l6c")
            run(*java, bundle, "create-matrix", tone, original, str(fixed).lower())
            original.write_bytes(augment(original.read_bytes()))
        cases = [("tone", tone, False),
                 ("collection-l6c", root / "collection-source.l6c", True),
                 ("collection-vwb", root / "collection-source.vwb", True),
                 ("fixed-vwb", root / "fixed-source.vwb", True)]
        cases[2][1].write_bytes(cases[1][1].read_bytes())
        for label, source, is_bundle in cases:
            initial = source.read_bytes()
            reader = [*java, bundle, "inspect"] if is_bundle else [*java, preset]
            odd_bytes = initial + chunk(b"XODD", b"xyz")
            odd_bytes = odd_bytes[:4] + (len(odd_bytes) - 8).to_bytes(4, "big") + odd_bytes[8:]
            odd = root / f"{label}-odd.bin"
            odd.write_bytes(odd_bytes)
            java_odd = subprocess.run([str(arg) for arg in [*reader, odd]], text=True, capture_output=True)
            assert java_odd.returncode != 0 and "EOFException" in java_odd.stderr
            odd_copy = root / f"{label}-odd-copy.bin"
            run(binary, "podxt", "copy", odd, odd_copy, env=env)
            assert odd_copy.read_bytes() == odd_bytes
            before = run(*reader, source)
            clone = root / f"{label}-copy.bin"
            run(binary, "podxt", "copy", source, clone, env=env)
            assert clone.read_bytes() == initial and run(*reader, clone) == before
            html = root / f"{label}.html"
            run(binary, "podxt", "export", source, html, env=env)
            assert html.is_file() and source.read_bytes() == initial
            save_as = root / f"{label}-saved.bin"
            script = root / f"{label}.txt"
            script.write_text(f"open podxt {source}\npodxt edit --name 'Matrix Edited'\nsave --confirm\nsave-as {save_as}\nquit\n")
            run(binary, "session", script, cwd=root, env=env)
            saved = source.read_bytes()
            assert saved == save_as.read_bytes()
            assert saved.count(b"unknown-") == initial.count(b"unknown-")
            observed = run(*reader, source)
            assert observed == run(*reader, save_as)
            if is_bundle:
                expected = before.replace("preset\t1\t0\tPreset 1:0\t", "preset\t1\t0\tMatrix Edited\t", 1)
            else:
                expected = before.replace("name\tMatrix Tone\n", "name\tMatrix Edited\n", 1)
            assert observed == expected, f"{label}: Java projection changed beyond the edited name"
            java_saved = root / f"{label}-java-saved.bin"
            if is_bundle:
                assert run(*java, bundle, "resave", source, java_saved) == observed
            else:
                assert run(*java, preset, source, java_saved) == observed
            assert "Matrix Edited" in run(binary, "podxt", "inspect", java_saved, env=env)
            if is_bundle:
                extracted = root / f"{label}-extract.l6t"
                run(binary, "podxt", "extract", source, extracted, "2:1", env=env)
                assert "name\tMatrix Edited\n" in run(*java, preset, extracted)
            for target in (0x00070004, 0x0003000b, 0xdeadbeef):
                wrong = bytearray(initial)
                pinf = wrong.index(b"PINF")
                wrong[pinf + 12:pinf + 16] = target.to_bytes(4, "big")
                bad = root / f"{label}-wrong-{target:08x}.bin"
                bad.write_bytes(wrong)
                for action in ("copy", "export"):
                    destination = root / f"{label}-{action}-{target:08x}.bin"
                    attempt = subprocess.run([str(binary), "podxt", action, str(bad), str(destination)], env=env, capture_output=True)
                    assert attempt.returncode != 0 and not destination.exists()
                if not is_bundle:
                    # Single-tone copy/export remain target-preserving. Editor
                    # opening follows the original's separate translation path.
                    expected = "1" if target == 0x0003000b else "0"
                    assert run(*java, compatibility, bad).strip() == expected
                    if target == 0x0003000b:
                        translated = root / "bass-translated.l6t"
                        session = root / "bass-session.txt"
                        session.write_text(f"open podxt {bad}\nsave-as {translated}\nquit\n")
                        result = run(binary, "session", session, cwd=root, env=env)
                        assert "models in this tone are not supported" in result
                        assert "device\t0003000a\n" in run(*java, preset, translated)
                        assert bad.read_bytes() == wrong
            print(f"PASS {label}: Java open and edited Save/Save As; Rust byte-preserving import, copy, HTML export and wrong-target refusal")
    print("Java reads known fields; unknown-chunk retention and backup protection are Rust checks, not Java writer parity. Java rejects odd unknown chunks with EOFException, which Rust retains. Bass individual-tone editor opening translates to a new PODxt Live draft; direct copy/export retain strict target admission.")


if __name__ == "__main__":
    main()
