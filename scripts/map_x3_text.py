"""Locate POD X3 UI phrases in the word-swapped firmware text.

A phrase is present when those exact bytes occur in the word-swapped image
and the bytes on either side are not ASCII letters or digits. Offsets are
file offsets. The same phrase in both ARM copies is reported twice.
"""

import argparse
import json
from pathlib import Path

from map_x3_container import BEAN_SHA256, LIVE_SHA256, parse_archive
from map_x3_models import word_swap

# Phrases whose presence is part of the pinned index. "both" must occur in
# each image. "live" must occur in the live image and must be absent from bean.
PHRASES = (
    ("both", "of Tone 1 and Tone 2?"),
    ("both", "Reset ALL User Presets,"),
    ("both", "SWAP TONE 1/TONE 2"),
    ("both", "RESET USER PRESETS"),
    ("both", "Using Line 6 Monkey"),
    ("both", "Please Update Variax"),
    ("both", "No User Bank Loaded"),
    ("both", "No Models Loaded"),
    ("both", "LOAD SETTINGS TO TONE 1 ONLY"),
    ("both", "LOAD SETTINGS TO TONE 2 ONLY"),
    ("both", "Dual Tone Blends"),
    ("both", "Dual Tone Pairs"),
    ("both", "VARIAX 500/700"),
    ("both", "VARIAX ACOUSTIC"),
    ("both", "This Is Tone 2"),
    ("both", "FX Loop - One Tone Only"),
    ("both", "Save To:"),
    ("both", "MIDI CH"),
    ("both", "TUNER"),
    ("live", "SYSEX TONE SEND"),
    ("live", "SYSEX TONE RECEIVE"),
    ("live", "Bad SysEx Format"),
    ("live", "Receiving SysEx Patch"),
)


def phrase_offsets(swapped, phrase):
    token = phrase.encode("ascii")
    found = []
    cursor = 0
    while True:
        offset = swapped.find(token, cursor)
        if offset < 0:
            break
        before = swapped[offset - 1] if offset else 0
        after = swapped[offset + len(token)] if offset + len(token) < len(swapped) else 0
        if not (48 <= before <= 57 or 65 <= before <= 90 or 97 <= before <= 122):
            if not (48 <= after <= 57 or 65 <= after <= 90 or 97 <= after <= 122):
                found.append(f"0x{offset:x}")
        cursor = offset + 1
    return found


def index_text(bean_blob, live_blob):
    _, bean = parse_archive(bean_blob, BEAN_SHA256)
    _, live = parse_archive(live_blob, LIVE_SHA256)
    bean_text = word_swap(bean)
    live_text = word_swap(live)
    rows = []
    for scope, phrase in PHRASES:
        bean_hits = phrase_offsets(bean_text, phrase)
        live_hits = phrase_offsets(live_text, phrase)
        if scope == "both" and (not bean_hits or not live_hits):
            raise ValueError(f"missing shared phrase {phrase!r}")
        if scope == "live" and (bean_hits or not live_hits):
            raise ValueError(f"live-only phrase {phrase!r} has the wrong image")
        rows.append({
            "phrase": phrase,
            "scope": scope,
            "bean_file_offsets": bean_hits,
            "live_file_offsets": live_hits,
        })
    return {
        "audit": "POD X3 UI phrase locations",
        "issue": 502,
        "encoding": "search the image after reversing the four bytes of each 32-bit word",
        "phrases": rows,
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--bean", type=Path, required=True)
    parser.add_argument("--live", type=Path, required=True)
    parser.add_argument("--check", type=Path)
    args = parser.parse_args()
    try:
        result = index_text(args.bean.read_bytes(), args.live.read_bytes())
        if args.check is None:
            print(json.dumps(result, indent=2))
        elif result != json.loads(args.check.read_text()):
            raise ValueError(f"phrase index differs from {args.check}")
        else:
            print("PASS: POD X3 UI phrase index")
    except (OSError, ValueError) as error:
        parser.exit(1, f"{parser.prog}: {error}\n")


if __name__ == "__main__":
    main()
