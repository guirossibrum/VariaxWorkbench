"""Exercise the original PODxt Live map on synthetic file data only.

Usage: python3 scripts/verify_podxt_normalization.py JAVA LOCAL_JAR
"""
import itertools
import json
import os
import subprocess
import sys
import tempfile
from pathlib import Path
from verify_podxt_legacy_repair import chunk, fixture, word

ROOT = Path(__file__).resolve().parents[1]


def populated_fixture(post, model_set=(0x2050000, 0x2030004, 0x2020002, 0x2040005), mode="normal"):
    info = word(1) + word(0x3000A) + b"\0A" + bytes(62) + word(0x3000000) + word(0)
    models = []
    entries = [(0x30000, 0x20001), (0x20003, model_set[0]),
               (0x50003 if post else 0x20004, model_set[1]),
               (0x50004 if post else 0x20005, model_set[2]),
               (0x50005 if post else 0x20006, model_set[3])]
    if mode == "dual":
        entries.extend([(0x50003, model_set[1]), (0x50004, model_set[2]), (0x50005, model_set[3])])
    if mode == "basscab":
        entries.append((0x30001, 0x1030001))
    for slot, model_id in entries:
        records = b"".join(chunk(b"PARM", word(0x3F100000 + i) + word(2 if mode == "unusual" else 0) + word(0x3F000000 + i)) for i in range(6))
        if mode == "missing":
            records = b""
        if mode == "duplicate":
            records += chunk(b"PARM", word(0x3F100001) + word(1) + word(0x3E800000))
        models.append(chunk(b"LIST", b"MODL" + chunk(b"MINF", word(model_id) + word(slot) + bytes([0, 0, 0, 0x80 if mode == "signed" else 1])) + records))
    return chunk(b"FORM", b"L6PA" + chunk(b"PINF", info) + chunk(b"LIST", b"PATC" + b"".join(models)))


def main():
    java, jar = map(Path, sys.argv[1:3])
    fields = ["30000", "30000:100003", "30000:100000", "30001", "30001:0",
              "30003", "30003:100000", "50000", "50000:100000", "50000:100001",
              "20000", "20000:0", "20000:3"]
    expected = """30000 model ffffffff 1
30000:100003 1 00000000
30000:100000 1 00000000
30001 model ffffffff 1
30001:0 0 00000000
30003 model 020b0002 0
30003:100000 1 00000000
50000 model 020b0001 0
50000:100000 1 00000000
50000:100001 1 00000000
20000 model 020b0000 0
20000:0 1 00000000
20000:3 1 00000000
"""
    with tempfile.TemporaryDirectory(prefix="podxt-normalization-") as directory:
        source = Path(directory) / "synthetic.l6t"
        source.write_bytes(fixture())
        selectors = subprocess.run([str(java), "-Djava.awt.headless=true", "-cp", str(jar), str(ROOT / "scripts/VerifyPodxtNormalization.java"), str(source), "0", "--selectors"], capture_output=True, text=True, check=True).stdout.splitlines()
        table = json.loads((ROOT / "research/podxt-live-parameters.json").read_text())["parameters"]
        expected_selectors = [f"{row['selector']:08x}" for row in table if row.get("selector") is not None][:97]
        assert selectors == expected_selectors and len(selectors) == 97
        result = subprocess.run([str(java), "-Djava.awt.headless=true", "-cp", str(jar),
                                 str(ROOT / "scripts/VerifyPodxtNormalization.java"),
                                 str(source), "18", *fields], capture_output=True, text=True, check=True)
        assert result.stdout == expected, result.stdout
        fields = ["20003", "20003:100001", "20004", "20004:100000", "20004:100001", "20004:200000", "20005", "20005:100000", "20006", "20002", "20002:1", "20001", "20001:3", "30004", "30004:100008", "10000", "10000:200001", "10000:200009", "10000:20000a"]
        expected = """20003 model ffffffff 0
20003:100001 0 00000000
20004 model ffffffff 0
20004:100000 1 00000000
20004:100001 0 00000000
20004:200000 0 00000000
20005 model ffffffff 0
20005:100000 1 00000000
20006 absent
20002 model 02060000 0
20002:1 1 00000000
20001 model 02070000 1
20001:3 1 00000000
30004 model 020c0002 0
30004:100008 0 00000000
10000 model 00000000 0
10000:200001 1 00000000
10000:200009 0 00000000
10000:20000a 0 3f000000
"""
        result = subprocess.run([str(java), "-Djava.awt.headless=true", "-cp", str(jar), str(ROOT / "scripts/VerifyPodxtNormalization.java"), str(source), "97", *fields], capture_output=True, text=True, check=True)
        assert result.stdout == expected, result.stdout
        cases = [("legacy", fixture())]
        sets = [(0x2050000, 0x2030004, 0x2020002, 0x2040005),
                (0x20a000a, 0x2030006, 0x202000d, 0x2040002),
                (0x2050002, 0x2030012, 0x202000c, 0x2040004),
                (0x2000004, 0x203001f, 0x202000f, 0x2040008)]
        for model_set in sets:
            for post in (False, True):
                cases.append((f"models-{model_set}-{post}", populated_fixture(post, model_set)))
        if "--exhaustive" in sys.argv[3:]:
            layouts = json.loads((ROOT / "research/podxt-live-parameters.json").read_text())["layouts"]
            blocks = [[row["model_id"] for row in layouts if row["block"] == block] for block in ("stomp", "mod", "delay", "reverb")]
            for index, model_set in enumerate(zip(*[itertools.cycle(block) for block in blocks])):
                if index >= max(map(len, blocks)):
                    break
                for post in (False, True):
                    cases.append((f"exhaustive-{index}-{post}", populated_fixture(post, model_set)))
        for mode in ("unusual", "missing", "duplicate", "signed", "basscab"):
            for post in (False, True):
                cases.append((f"{mode}-{post}", populated_fixture(post, mode=mode)))
        cases.append(("dual", populated_fixture(False, mode="dual")))
        for name, content in cases:
            source.write_bytes(content)
            java_dump = subprocess.run([str(java), "-Djava.awt.headless=true", "-cp", str(jar), str(ROOT / "scripts/VerifyPodxtNormalization.java"), str(source), "97", "--dump"], capture_output=True, text=True, check=True).stdout.splitlines()
            env = os.environ.copy()
            env["PODXT_NORMALIZATION_FIXTURE"] = str(source)
            rust_result = subprocess.run(["cargo", "test", "--offline", "--all-features", "--lib", "emit_synthetic_normalization_projection", "--", "--nocapture"], cwd=ROOT, env=env, capture_output=True, text=True, check=True)
            rust_dump = [line.split("PROJECTION ", 1)[1] for line in rust_result.stdout.splitlines() if "PROJECTION " in line]
            assert rust_dump and sorted(java_dump) == sorted(rust_dump), (name, sorted(set(java_dump)-set(rust_dump)), sorted(set(rust_dump)-set(java_dump)))
    print("PASS PODxt Live map selectors: synthetic full-pass projections and early selector examples")


if __name__ == "__main__":
    main()
