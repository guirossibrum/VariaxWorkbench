"""Check the owner card's command blocks against offline Workbench help."""

import argparse
from pathlib import Path
import re
import shlex
import subprocess


CARD = Path(__file__).resolve().parents[1] / "docs" / "test-cards/cli-owner-test-card.md"
FLAG = re.compile(r"--[a-z][a-z0-9-]*")
WORD = re.compile(r"[a-z][a-z0-9-]*")
# Fixed help entry points. Card contents never become subprocess arguments.
HELP = {
    "root": ("--help",),
    "device": ("device", "--help"),
    "diagnostics": ("diagnostics", "--help"),
    "podxt-session": ("device", "edit-session", "--help"),
    "editor-session": ("session", "--help"),
}


def command_index(topic, help_text):
    commands = {}
    locker = False
    for line in help_text.splitlines():
        if topic == "editor-session" and line.startswith("PODxt Tone Locker in an editor session "):
            locker = True
            continue
        if not line.startswith("  "):
            continue
        usage = line.strip()
        if topic in {"device", "diagnostics"}:
            prefix = f"variax-workbench {topic} "
            if not usage.startswith(prefix):
                continue
            usage = usage.removeprefix("variax-workbench ")
        if topic == "root":
            signature = re.split(r"\s{2,}", usage, maxsplit=1)[0]
            # Root help advertises --version as an alias in the description.
            if signature == "version" and "--version" in FLAG.findall(usage):
                commands[("--version",)] = set()
            usage = signature
        # Some help rows repeat the verb for an alternative, such as Locker revert.
        verb = usage.split(maxsplit=1)[0]
        alternatives = re.split(rf" \| (?={re.escape(verb)} )", usage)
        for form in alternatives:
            path = ["podxt", "device-locker"] if locker else []
            for word in form.split():
                if not WORD.fullmatch(word):
                    break
                path.append(word)
            if path:
                commands.setdefault(tuple(path), set()).update(FLAG.findall(form))
    return commands


def check_card(card, help_by_topic):
    indexes = {
        topic: command_index(topic, help_by_topic[topic]) for topic in HELP
    }
    # Session help points to the same registered download parser and flags.
    download = ("device", "download")
    if download in indexes["editor-session"] and download in indexes["device"]:
        indexes["editor-session"][download].update(indexes["device"][download])
    errors = []
    seen_devices = set()
    checked = 0
    block = None
    for number, line in enumerate(card.splitlines(), 1):
        if line.startswith("```"):
            block = line[3:] if block is None else None
            continue
        if block not in {"sh", "podxt-session", "editor-session"}:
            continue
        try:
            words = shlex.split(line, comments=True)
        except ValueError as error:
            errors.append(f"line {number}: {error}")
            continue
        if not words:
            continue
        topic = block
        if block == "sh":
            if words.pop(0) != "$WB" or not words:
                errors.append(f'line {number}: expected a "$WB" command')
                continue
            topic = words[0] if words[0] in {"device", "diagnostics"} else "root"
        command = max(
            (path for path in indexes[topic] if tuple(words[:len(path)]) == path),
            key=len,
            default=None,
        )
        if command is None:
            errors.append(f"line {number}: command missing from {topic} help: {line}")
            continue
        unknown = {
            word for word in words[len(command):] if word.startswith("--")
        } - indexes[topic][command]
        if unknown:
            errors.append(f"line {number}: flags missing from help: {', '.join(sorted(unknown))}")
        if topic == "device":
            seen_devices.add(command)
        checked += 1
    if not checked:
        errors.append("no commands found in the card")
    if not indexes["device"]:
        errors.append("no device commands found in device help")
    for command in sorted(indexes["device"].keys() - seen_devices):
        errors.append(f"device command missing from card: {' '.join(command)}")
    return checked, errors


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("binary", type=Path, help="path to the variax-workbench CLI")
    parser.add_argument("--card", type=Path, default=CARD)
    args = parser.parse_args()
    try:
        help_by_topic = {
            topic: subprocess.run(
                [str(args.binary.resolve()), *command],
                check=True, capture_output=True, text=True, timeout=15,
                stdin=subprocess.DEVNULL,
            ).stdout
            for topic, command in HELP.items()
        }
        checked, errors = check_card(args.card.read_text(encoding="utf-8"), help_by_topic)
    except (OSError, ValueError, subprocess.SubprocessError) as error:
        parser.exit(1, f"{error}\n")
    if errors:
        parser.exit(1, "\n".join(errors) + "\n")
    print(f"Checked {checked} card commands against offline help.")


if __name__ == "__main__":
    main()
