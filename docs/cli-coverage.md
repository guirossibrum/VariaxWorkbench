# CLI coverage

Run the following command to generate the Markdown action inventory from the
registry. It works with core-only, GUI-only, and USB builds.

```sh
cargo run --offline --no-default-features --bin variax-workbench -- coverage
```

Each row is implemented by a named command or pending on
[#316](https://github.com/guirossibrum/VariaxWorkbench/issues/316) under one of
the splits below. The parent issue is the tracker until the Gatekeeper files
the child issues and updates the corresponding registry entries. There are
zero approved exemptions.

The inventory uses the typed Shell, Device Check, Variax, PODxt, HD500X,
Recording, shared widget, and Rig Check actions from the
[session log](session-log.md). Gestures, shortcuts, target slots, and argument
values can share a command for the same operation. For example, six tuning
strings can use one command with a string selector. Menu and dialog choices
remain in the inventory so their outcomes can be represented by command
selection, options, cancellation, or explicit confirmation. Logged internal
phases inherit the corresponding workflow. Register user-selectable behavior
through those typed action boundaries, including controls that have no logging
producer yet. Rust's exhaustive matches catch additions to the action types.
A GUI control wired around the typed boundary still requires review.

The offline device help uses the current shared product profiles, archived
firmware declarations, and capability matrix. The GUI test checks the actual
desktop registration and connected discovery registrations against the
profiles. The selector takes already-eligible logical units. It selects a
single match by family and requires an explicit unit ID when the family has
multiple matches. A Variax connected through a PODxt Live is a separate logical
unit. Device help describes catalogue facts. Connected capability decisions
still require the same verification and admission as the GUI.

```sh
variax-workbench device capabilities
variax-workbench device capabilities podxt
variax-workbench diagnostics log-default-level
```

New device commands must reuse the GUI's family operations, compile-time
switches, `run_if_unlocked` gates, consent and confirmation rules, Rig Check
prerequisites, and typed session logging. Destructive commands must require
explicit confirmation flags. Use fake transports in tests and leave real runs
to the owner.

## Proposed follow-ups

Each proposed child is scoped to a 30–60 minute implementation slice. If the
required shared refactor exceeds the slice, keep its affected rows pending and
file the next focused child under the same heading.

### Offline files and libraries

Start with Variax bank/collection inspection, extraction and replacement plus
a common atomic copy workflow. Add PODxt and HD500X in separate 30–60 minute
children for each family's open, draft/edit, save, management and export paths.
Keep file-target validation, in-place Save policy, and opaque bytes intact.
Tuning presets, swap/clipboard workflows and multi-step undo/redo need their own
bounded file-workflow follow-up.

### Shell and diagnostics

Expose Help/diagnostics status, explicit log selection and atomic export,
including collisions and cancelled destinations. Give navigation and close
decisions scriptable equivalents where they affect state. Follow with separate
bounded Recording simulation and report tools that reuse offline inputs and
format writers.

### Rig Check

```sh
variax-workbench rig-check practice rig-check-practice.txt
variax-workbench rig-check report-show rig-check-practice.txt
variax-workbench rig-check report-last REPORT_DIR
variax-workbench rig-check report-copy rig-check-practice.txt new-copy.txt
```

Practice accepts the same terminal responses as the standalone runner. Enter
`accept` at the start notice, then use `Back` to review a result. On an
eligible skipped result, enter `run skipped`, `open check card` and `run`.
Continue returns to the pending step. Declining the start notice leaves no
report. A stopped run keeps its results. Practice publishes the report
atomically when the runner returns. Use a `.txt` filename for discovery
with `report-last`. The save requires a new path.

`report-show` and `report-copy` accept an explicit Practice or Real report,
including reports saved under macOS Application Support. `report-last`
takes the folder to search and reads the newest valid `.txt` report there.
Review and copying work without the companion checkpoint. Omit the destination
from `report-copy` for a path prompt, where an empty line or EOF cancels.
[#348](https://github.com/guirossibrum/VariaxWorkbench/issues/348)

### Rig Check real continuation

Continue a real run, review its source and handle recovery before a fresh
real run in a separate child of [#316](https://github.com/guirossibrum/VariaxWorkbench/issues/316).
Reuse the existing terminal runner, readiness policy and explicit save
confirmation.

### Device reads

Start with existing discovery and connected-unit verification and return
supported operations for the selected model, firmware and route. Use separate
children for each family's current settings and read/backup paths, including
Device Check consent, cancellation and checked release. Report incomplete or
unverified reads explicitly.

### Live edits

Start with one family's staged validation and one existing checked buffer edit.
Split the other family and the remaining controls into bounded children.
Preserve draft vs. live intent, read-back, cancellation and restoration rules.

### Recall

Add confirmed PODxt channel recall and verified outcome first. Keep Variax
stored recall and linked model recall in their own children using their
existing checks and verified return behavior.

### Stores

Start with one existing explicit single-slot store in a family, including the
verified backup, Rig Check prerequisites, path switch and confirmation.
Use separate children for other family stores and Sync. Preserve the existing
silent-timeout stop, read-back and cleanup policy.

### Catalogue only capabilities

These rows track declarations that have no eligible app workflow today.
Examples include unverified extension families, unsupported cross-family
operations, firmware installs or resets, and live audio that is outside
current permissions. They remain on #316 for CLI coverage if the corresponding
app capability gains scope and approval.
