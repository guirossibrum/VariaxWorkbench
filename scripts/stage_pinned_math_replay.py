"""Copy the existing #424 offline corpus into a private, portable directory."""

import argparse
import json
from pathlib import Path
import shutil


def stage(artifacts, factory, destination):
    reports = artifacts / "analysis" / "reports"
    trace = artifacts / "analysis" / "extracted" / "reference-data" / "math-runtime-audit-v1"
    report = reports / "coefficient-generator-tests-initialized-host-libm-v2-budget200m.json"
    generator = json.loads(report.read_bytes())
    fixtures = artifacts / generator["fixture_directory"]
    inputs = [f'{row["fixture_stem"]}.input.bin' for row in generator["records"]]
    mappings = [
        (trace / "observed-math-inputs.json", Path("observed-math-inputs.json")),
        (report, Path("generator-report.json")),
        *((fixtures / name, Path("generator") / name) for name in inputs),
        *((factory / f"slot-{slot:02}.vwm", Path("factory") / f"slot-{slot:02}.vwm")
          for slot in range(60)),
    ]

    for source, _ in mappings:
        if not source.is_file():
            raise FileNotFoundError(source)

    destination.mkdir(mode=0o700)
    try:
        (destination / "generator").mkdir()
        (destination / "factory").mkdir()
        for source, relative in mappings:
            with source.open("rb") as original, (destination / relative).open("xb") as copy:
                shutil.copyfileobj(original, copy)
    except BaseException:
        shutil.rmtree(destination)
        raise


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("artifact_root", type=Path, help="Checkout containing the recorded analysis/")
    parser.add_argument("factory_presets", type=Path, help="Existing private slot-00.vwm through slot-59.vwm")
    parser.add_argument("destination", type=Path, help="New directory on private storage")
    args = parser.parse_args()
    stage(args.artifact_root, args.factory_presets, args.destination)


if __name__ == "__main__":
    main()
