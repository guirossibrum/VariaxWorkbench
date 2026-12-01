#!/usr/bin/env python3
"""Check research/line6-edit-models.json against the local Line 6 Edit 3.06 CFR.

The script compares hashes, catalog ids, and required packet fields. It does
not print decompiled source, and it does not open a device.
"""

import hashlib
import json
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
PACKET = ROOT / "research" / "line6-edit-models.json"
REQUIRED = (
    "number",
    "title",
    "family",
    "windows_macos",
    "classes",
    "methods",
    "messages",
    "differs_from_podxt_live",
    "topology",
    "catalogs",
    "parameter_map",
    "file_targets",
    "refusals",
    "reuse",
    "fixtures",
    "unverified",
)
PINS = (
    "f0 00 01 0c 03 75 f7",
    "f0 00 01 0c 03 50 f7",
    "f0 00 01 0c 03 51 f7",
    "f0 00 01 0c 03 72 f7",
    "f0 00 01 0c 03 14 f7",
    "f0 00 01 0c 01 00 01 f7",
)
ARRAYS = {
    "guitar_xt": (
        "modules/sharctone/device/podxt/L6PODxtParamMap.java",
        ("AMP_MODELS", "CAB_MODELS", "STOMP_MODELS", "MOD_MODELS", "DELAY_MODELS", "REVERB_MODELS", "WAH_MODELS"),
    ),
    "bass": (
        "modules/sharctone/device/basspodxt/L6BassPODxtParamMap.java",
        ("AMP_MODELS", "CAB_MODELS", "STOMP_MODELS", "MOD_MODELS", "DELAY_MODELS", "REVERB_MODELS"),
    ),
    "flextone_iii": (
        "modules/sharctone/device/flex3/L6Flextone3ParamMap.java",
        ("AMP_MODELS", "CAB_MODELS", "STOMP_MODELS", "MOD_MODELS", "DELAY_MODELS", "REVERB_MODELS"),
    ),
    "hd147": (
        "modules/sharctone/device/hd147/L6HD147ParamMap.java",
        ("AMP_MODELS", "CAB_MODELS", "STOMP_MODELS", "MOD_MODELS", "DELAY_MODELS", "REVERB_MODELS"),
    ),
}


def fail(message):
    print(f"check_line6_edit_models: {message}", file=sys.stderr)
    return 1


def cfr_root():
    common = subprocess.check_output(
        ["git", "-C", str(ROOT), "rev-parse", "--git-common-dir"], text=True
    ).strip()
    common_path = Path(common)
    if not common_path.is_absolute():
        common_path = (ROOT / common_path).resolve()
    root = common_path.parent / "analysis" / "decompiled" / "applications" / "Line 6 Edit 3.06"
    windows = root / "Windows" / "Java (CFR)"
    macos = root / "macOS" / "Java (CFR)"
    if not windows.is_dir() or not macos.is_dir():
        raise SystemExit("CFR trees are not available beside the main checkout")
    return windows, macos


def ints_of(body):
    vals = []
    for tok in body.split(","):
        tok = tok.strip()
        if not tok:
            continue
        if tok == "Integer.MAX_VALUE":
            vals.append(None)
        else:
            vals.append(int(tok, 16) if tok.lower().startswith(("0x", "-0x")) else int(tok, 0))
    return vals


def array(src, name):
    if re.search(rf"{name}\s*=\s*new int\[0\];", src):
        return []
    match = re.search(rf"{name}\s*=\s*new int\[\]\{{(.*?)\}};", src, re.S)
    if not match:
        raise SystemExit(f"missing catalog {name}")
    return ints_of(match.group(1))


def pack_groups(src):
    match = re.search(r"public boolean IsModelInstalled\(int n\) \{(.*?)\n    public ", src, re.S)
    if not match:
        raise SystemExit("missing IsModelInstalled")
    parts = re.split(r"return bl4;|return bl3;|return bl2;|return bl;", match.group(1))
    names = ("metal_shop", "collector_classics", "fx_junkie", "bass_pack")
    groups = {}
    for name, part in zip(names, parts):
        ids = []
        for tok in re.findall(r"case\s+(0x[0-9A-Fa-f]+|\d+)\s*:", part):
            ids.append(int(tok, 16) if tok.lower().startswith("0x") else int(tok))
        groups[name] = ids
    return groups


def main():
    windows, macos = cfr_root()
    packet = json.loads(PACKET.read_text())
    if packet.get("schema") != 1:
        return fail("schema is not 1")
    issues = packet.get("issues")
    numbers = [item.get("number") for item in issues]
    if numbers != list(range(482, 502)):
        return fail(f"issue numbers are {numbers}")
    for item in issues:
        missing = [key for key in REQUIRED if key not in item or item[key] in ("", [], None)]
        if missing:
            return fail(f"#{item.get('number')} missing {missing}")
        if item["windows_macos"] != "byte-identical for every class in classes[]":
            return fail(f"#{item['number']} windows/macOS note changed")
        if not item["unverified"]:
            return fail(f"#{item['number']} has no unverified list")
    text = PACKET.read_text().lower()
    for pin in PINS:
        if pin not in text:
            return fail(f"missing pinned bytes {pin}")
    if "decompiled with cfr" in text or "public boolean" in text:
        return fail("packet contains source text")

    known = {row["path"]: row["sha256"] for row in packet["classes"]}
    if len(known) != 33:
        return fail(f"expected 33 classes, found {len(known)}")
    for rel, digest in known.items():
        win = (windows / rel).read_bytes()
        mac = (macos / rel).read_bytes()
        if hashlib.sha256(win).hexdigest() != digest or hashlib.sha256(mac).hexdigest() != digest:
            return fail(f"hash changed for {rel}")

    catalogs = packet["catalogs"]
    for key, (rel, names) in ARRAYS.items():
        src = (windows / rel).read_text(errors="replace")
        for name in names:
            if array(src, name) != catalogs[key][name]:
                return fail(f"catalog {key}.{name} does not match the CFR")
    pod = (windows / "modules/pod2/device/L6POD2ParamMap.java").read_text(errors="replace")
    for name in ("m_amp_model_list", "m_cab_model_list", "m_fx_model_list", "m_reverb_model_list"):
        if array(pod, name) != catalogs["pod2"][name]:
            return fail(f"catalog pod2.{name} does not match the CFR")
    vetta = (windows / "modules/vetta/device/L6VettaParamMap.java").read_text(errors="replace")
    amp = array(vetta, "AMP_MODEL_LIST")
    cab = array(vetta, "CAB_MODEL_LIST")
    pairs = [[amp[i], amp[i + 1]] for i in range(0, len(amp), 2)]
    if pairs != catalogs["vetta"]["amp_pairs"] or cab != catalogs["vetta"]["cab_ids"]:
        return fail("Vetta amp or cab catalog does not match the CFR")
    if len(pairs) != 80 or len(cab) != 28:
        return fail("unexpected Vetta catalog size")

    packs = pack_groups((windows / "modules/sharctone/device/podxt/L6PODxtDevice.java").read_text(errors="replace"))
    for name, ids in packs.items():
        if ids != packet["pack_model_ids"][name]["model_ids"]:
            return fail(f"pack group {name} does not match the CFR")
    param = (windows / "modules/sharctone/device/L6SharcToneParamMap.java").read_text(errors="replace")
    if "new int[]{0x2060000}" not in param:
        return fail("inherited wah id changed")
    if catalogs["flextone_iii"]["AMP_MODELS"] == catalogs["hd147"]["AMP_MODELS"]:
        return fail("Flextone III and HD147 amp lists were not supposed to match")
    if catalogs["flextone_iii"]["CAB_MODELS"] != catalogs["hd147"]["CAB_MODELS"]:
        return fail("shared amplifier cab list changed")
    print(f"check_line6_edit_models: 20 issues, {len(known)} classes, catalogs match")
    return 0


if __name__ == "__main__":
    sys.exit(main())
