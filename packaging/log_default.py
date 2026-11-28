"""Verify the default level embedded in a thin Workbench executable."""
import argparse
from pathlib import Path
import re

REPORT_PREFIX = "Workbench default log level: "
MARKER = rb"Variax Workbench log default v1: ([A-Z]+)\n"


def verify_executable(executable, expected):
    levels = re.findall(MARKER, executable)
    if levels != [expected.encode("ascii")]:
        raise ValueError(f"Expected one compiled Workbench log default of {expected}, found {levels}")
    return expected


def verify_report(lines, expected):
    values = [line[len(REPORT_PREFIX):] for line in lines if line.startswith(REPORT_PREFIX)]
    if values != [expected]:
        raise ValueError(f"Expected one Workbench default log level of {expected}, found {values}")
    return values[0]


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("expected", choices=("TRACE", "ERROR"))
    parser.add_argument("executables", type=Path, nargs="+")
    args = parser.parse_args()
    for executable in args.executables:
        try:
            verify_executable(executable.read_bytes(), args.expected)
        except (OSError, ValueError) as error:
            parser.exit(1, f"{executable}: {error}\n")
    print(REPORT_PREFIX + args.expected)
