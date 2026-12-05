# Variax editor working-buffer test (#204)

See [generated switch availability](../switch-state.md) for automatic live
editing, physical draft replay and manual Send Edit Buffer. #410 decision 1
covers automatic live editing and explicit preset selection. Live editing is
the standard behavior, including with Follow selector off. Offline tests
check the editor sequences against Workbench 1.75.

Use a verified recorded library backup and the
[owner USB package](../release-build.md#private-owner-usb-build).
Linux and macOS use `gui,pinned-math,usb` (`pinned-glibc-corpus-v1`).
The session log
records the coefficient profile with each rendered live send. The editor
uses the bundled model library. To override it with local data,
place `variax-live-reference/models.tsv` beside the editor preferences,
along with `variax-live-reference/workbench.sha256`. The override requires
one Workbench digest per exact 3,276-byte candidate, including the muted
intermediate image for each tuning transition tested.

1. Connect the supported Variax 600 through PODxt Live, let identity finish,
   and select a downloaded library position. Record the starting position
   and sound.
2. Turn the guitar selector to another saved position and let Follow settle.
   Change the body or pickup model and move one pickup control in discrete
   steps. Listen to the changes and check the
   **Modified · not stored on device** marker. Move the editor's saved tone
   position control and listen for the linked tone change. Change the
   alternate-tuning Enable flag. Expect the muted difference followed by the
   final program and listen for the resulting tuning.
3. Select another position in the editor, then click the dirty position
   to audition its draft. Turn the guitar selector to a clean position
   and confirm the editor follows. Use the separate
   [Follow draft replay check](https://github.com/guirossibrum/VariaxWorkbench/issues/469)
   for the physical return to a dirty position.
4. Turn Follow selector off. Repeat a model change, a string shift, a
   saved tone position change and a saved preset click. Check that each
   plays and the editor keeps its selection when the guitar selector moves.
   After a disconnect and verified reconnect, confirm local edits remain.
5. Return to the starting position using the guitar selector. Confirm the
   stored preset still loads as it did before the test. Stop on an
   error or a busy rig. On send failure the editor retains the local edit
   and shows the reason. Record the time and keep the private session log
   if the guitar goes silent.

This path addresses the guitar working buffer. Stored-bank operations are
covered separately by #205.

## Manual Send Edit Buffer (#460)

Use this step only during an already approved owner run with
[G6 edit-buffer write](../hardware-gates.md#g6--edit-buffer-write) available.
Use the supported rig and owner USB package above. Wait for verified
connection and startup to finish before recording the manual action.

1. Turn **Follow selector** off. Select a known clean library position A in
   the editor and note its sound. Use the physical selector to recall a
   different saved position B. Check that B sounds distinct and that the
   editor still shows A.
2. Mark the time and choose **Guitar actions → Send Edit Buffer** once.
   Expect the guitar to sound like A while the editor and physical selector
   keep their positions. Correlate the typed `send_edit_buffer` result
   with disposition `applied` and one full `0x43` working-buffer upload and zero Program Changes, read-backs
   or stores in that action. This is the Workbench 1.75
   `SendDeviceEditBuffer` sequence.
3. Move the physical selector away from B and back to recall it. Confirm the
   saved B sound returns. Stop on unexpected sound, a busy rig or an error.
   Record the build, source revision, route, action time, audible result and
   checked release when the editor closes. If release reports a warning,
   record it and stop. Keep the session log private.

The [CLI equivalent](../cli-coverage.md#variax-playback-and-backup) runs in
`session` on supported Linux USB with a Variax model selected.
`variax send-edit-buffer [--unit ID] --yes --confirm` requires both device
consent and confirmation. If the owner run includes this CLI action,
record its checked release separately.
See the [offline evidence and remaining native acceptance](https://github.com/guirossibrum/VariaxWorkbench/issues/460#issuecomment-7434140525).

Use [#399](https://github.com/guirossibrum/VariaxWorkbench/issues/399#issuecomment-7426627969)
for Get adoption and Backup Bundle playback, and the
[paired macOS Get card](cli-owner-test-card.md#paired-macos-variax-get-check-435)
for the GUI and CLI read comparison.

## Prepare the optional local override offline

This override checks each candidate from the owner package against an
exact original-reference digest. Use the bundled models for the standard test.

Use the same Mac coefficient oracle and original Java mapping as
`scripts/verify_factory_programs.py`. The artifact root holds the pinned
Workbench inputs, JDK and Unicorn environment described in
[Reproducing references](../research/reproducing-references.md).
Use a fresh output directory named `variax-live-reference` beside the
editor preferences. Keep the files local.

Before the test, export the exact planned editor states
as `.vwm` copies. Include the initial model, each settled parameter edit,
the final state after each tuning toggle, every model the test will load,
and any manual Send candidate. Use discrete edits with planned values. Every changed sample that renders
a program needs its own reference digest. Mark the
destination of each tuning toggle as also requiring a muted render.
The transition uses the **new** tuning state and the mute flag.

From the repository root, build the offline CLI with
`cargo build --offline --no-default-features --bin variax-workbench`.
Run this preparation using the local Python described above. Replace the
sample file paths and repeat arguments as needed. Set `artifact_root` to
the absolute private artifact root and `reference_dir` to the new
absolute `variax-live-reference` directory. A `transition` argument
generates both the ordinary and the muted program for that file.

```sh
PYTHONPATH="$PWD/scripts" "$artifact_root/.tools/python/bin/python" - \
  "$artifact_root" "$reference_dir" "$PWD/target/debug/variax-workbench" \
  normal:/path/to/initial.vwm normal:/path/to/settled-edit.vwm \
  transition:/path/to/tuning-after-toggle.vwm <<'PY'
from hashlib import sha256
from pathlib import Path
import subprocess
import sys

from verify_factory_programs import CoefficientOracle, load_models, original_programs
from inspect_firmware import preserve

artifact_root, out, host = (Path(arg).resolve() for arg in sys.argv[1:4])
cases = [arg.split(":", 1) for arg in sys.argv[4:]]
assert cases and all(mode in ("normal", "transition") for mode, _ in cases)
assert subprocess.check_output([host, "math-profile"], text=True).strip() == "host-std-v1"
out.mkdir()
oracle = CoefficientOracle(artifact_root=artifact_root)
initial, manifest, _ = load_models(oracle, out)

def generate(settings, _mask):
    oracle.write(oracle.OBJECT, initial)
    return oracle.generate(settings)

hashes = []
for muted in (False, True):
    phase = out / ("muted" if muted else "normal")
    phase.mkdir()
    presets = phase / "presets"
    presets.mkdir()
    inputs = [Path(path) for mode, path in cases if not muted or mode == "transition"]
    if not inputs:
        continue
    for index, path in enumerate(inputs):
        preserve(presets / f"{index}.vwm", path.read_bytes())
    programs, _ = original_programs(
        artifact_root, phase, presets, generate, muted=muted, count=len(inputs)
    )
    for index, (path, program) in enumerate(zip(inputs, programs, strict=True)):
        rendered = phase / f"{index}.packed"
        flags = ["muted"] if muted else []
        subprocess.run(
            [host, "render-preset", presets / f"{index}.vwm", manifest, rendered, *flags],
            check=True,
        )
        if rendered.read_bytes() != program:
            raise SystemExit(f"Workbench mismatch: {path} (muted={muted})")
        digest = sha256(program).hexdigest()
        hashes.append(digest)
        print(f"{digest}  {path} (muted={muted})")
preserve(out / "workbench.sha256", ("\n".join(dict.fromkeys(hashes)) + "\n").encode())
PY
```

The manifest and special model definitions are prepared by `load_models`.
The hashes come from the original Workbench images after exact comparison
with Rust. An ordinary `0x3B` test needs the hash of the new fully rendered
candidate. The editor differential frame omits the checksum word. Read-back
evidence belongs to the separate difference audition procedure.
