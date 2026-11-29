# CLI coverage

Run the following command to generate the Markdown action inventory from the
registry. It works with core-only, GUI-only, and USB builds.

```sh
cargo run --offline --no-default-features --bin variax-workbench -- coverage
```

Each row names its CLI command or tracking issue. The parent
[#316](https://github.com/guirossibrum/VariaxWorkbench/issues/316) tracks the
splits that still need a child issue. There are zero approved exemptions.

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

[#344](https://github.com/guirossibrum/VariaxWorkbench/issues/344) covers the
first Variax file workflows. Use `variax --help` for the command list and
`variax edit --help` for edit options.

```sh
variax-workbench variax inspect library.vwb
variax-workbench variax extract library.vwb 1 0 model.vwm
variax-workbench variax replace library.vwb 1 0 model.vwm edited.vwb --confirm
variax-workbench variax edit edited.vwb --slot 1 0 --name Studio --output studio.vwb
variax-workbench variax edit studio.vwb --slot 1 0 --author Player --save --confirm
variax-workbench variax new collection studio.l6c
variax-workbench file copy studio.l6c archive.l6c
```

Bank and slot indices start at zero. Use `variax inspect FILE --slot BANK SLOT`
to inspect a model and its parameter IDs. Commands use the output path supplied
on the command line. Copies use atomic publication that refuses an existing
destination. In-place `--save --confirm` uses the editor's protected path and
external-change checks. Use `--cancel` in place of the output and confirmation
arguments to exit without opening the inputs. Existing scripts that use
`replace-preset` must also supply `--confirm`.

Pending Variax file actions remain on #344 until these next children are filed:

- **Variax document session workflows** for undo/redo, revert, dirty-document
  decisions, and model and bank clipboard/swap.
- **Variax tuning and pickup workflows** for saved tuning presets, multi-string
  operations, pickup-position presets, and editor selections and preferences.
- **Variax library import and export** for opening or converting verified
  backups, opening previously downloaded libraries, and HTML model lists.

PODxt [#345](https://github.com/guirossibrum/VariaxWorkbench/issues/345) and
HD500X [#346](https://github.com/guirossibrum/VariaxWorkbench/issues/346)
track their respective family file workflows.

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
