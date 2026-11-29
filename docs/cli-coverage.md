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

#### HD500X offline files (#346)

Use `variax-workbench hd500x --help` to see the registered commands. `inspect`
opens H5EP presets, H5ES setlists, and H5EB bundles using the editor's bounded
file parser. `extract INPUT OUTPUT SETLIST PRESET` exports an independent
child from a setlist or bundle. Use zero-based indices and setlist 0 for H5ES.
`save-copy INPUT OUTPUT` preserves the original file bytes, including opaque
data. File association leaves physical target applicability unknown.

Use `controls FILE SLOT` to find the supported selectors on a zero-based FX
slot. `edit INPUT OUTPUT SLOT …` accepts the shared editor's effect enable,
type-1, mapped and numeric controls. Octave Fuzz model replacements use
`defaults GROUP MODEL --confirm-reset`, with options from the GUI's fixed,
distortion, dynamics, and reverb defaults.

`choice INPUT SLOT TYPE MODEL KEY INDEX` validates one choice against the
current file and previews it without writing. Pass `--apply OUTPUT` to save
the changed copy or `--discard --confirm-discard` to discard the choice.
Each invocation opens the input and validates it afresh. Every output path
must be new. Pass `--cancel` alone after any subcommand to cancel before
opening the input.

HD500X will adopt the shared CLI session from
[#351](https://github.com/guirossibrum/VariaxWorkbench/issues/351). This covers retaining multiple staged choices and dirty entries across actions,
the close dialog's Save and Close, Discard Unsaved and Keep Editing decisions,
and retained menu and panel state.

#### PODxt Live files and libraries (#345)

```sh
variax-workbench podxt --help
variax-workbench podxt new-collection Set.l6c
variax-workbench podxt controls Set.l6c 1:1
variax-workbench podxt edit Set.l6c Set-draft.l6c --entry 1:1 --name "Opening tone" --set TEMPO 132
variax-workbench podxt duplicate Set-draft.l6c Set-two.l6c 1:1
variax-workbench podxt remove Set-two.l6c Set-final.l6c 1:2 --confirm
variax-workbench podxt export Set-final.l6c Set-list.html
```

`inspect` identifies the file by content and lists bank entries. `controls`
lists the selected tone's available edit keys, displayed units, and choice IDs.
Use `--block BLOCK` to inspect one group.
`edit` applies its requested changes in order and writes one copy after all
edits validate. Model pack eligibility uses the explicit `--packs` mask.
`move` reorders entries within a bank or folder and `extract` saves one entry.
`files` lists Tone Locker filename candidates. `backup-list` and
`backup-extract` validate a complete saved PODxt library before listing slots
or producing a tone or setup copy. All indices are one-based.

The PODxt editor's Save Copy policy applies to CLI writes. Use `--cancel` as
the output argument to cancel before input is opened. Removal and EQ reset
require `--confirm`.

PODxt adoption of the shared CLI session is tracked in
[#351](https://github.com/guirossibrum/VariaxWorkbench/issues/351). It covers
undo, redo, swap settings, and open and close decisions for an active draft.
The imported backup commands take a directory per invocation. Persistence
of the selected startup library remains on
[#345](https://github.com/guirossibrum/VariaxWorkbench/issues/345).

### Shell and diagnostics

Run `variax-workbench version` for the version and build shown in desktop Help.
The diagnostics commands work in core-only builds.

```sh
variax-workbench diagnostics status
variax-workbench diagnostics log-folder
variax-workbench diagnostics logs --data-dir /path/to/workbench-data
variax-workbench diagnostics status --log SESSION.jsonl
variax-workbench diagnostics export-log --log SESSION.jsonl --output NEW-COPY.jsonl
variax-workbench diagnostics export-log --cancel
```

`log-folder` prints a path for scripts. Add `--open` to use the same file-manager
action as the GUI. `status` reports that logging is inactive for the standalone
CLI and shows its compiled default level. With `--log`, it reports whether the
file is in use, records a shutdown, or reached the size limit. Archived logs
may omit a shutdown record when the minimum level excluded it.

Choose the source explicitly. For a log in use by an open desktop session,
use the desktop Diagnostics export so the writer can take the snapshot.
CLI export publishes a new copy atomically and refuses existing destinations.
Canceling leaves the filesystem untouched.

Stateful editor close and quit decisions remain on
[#347](https://github.com/guirossibrum/VariaxWorkbench/issues/347). The current
CLI runs one operation per invocation and has no open editor tabs or pending
drafts. A focused follow-up should reuse the GUI's dirty-item checks and family
save paths in a scriptable editor session. It should cover Keep editing,
explicit discard confirmation, Save and Save As, and Quit across affected tabs.
Recording simulation and report tools can follow as separate bounded work.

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

```sh
variax-workbench rig-check run
variax-workbench rig-check continue REPORT
```

Real Rig Check starts at the same consent notice as the GUI, uses its
readiness and recovery checks, and asks before each step. Save steps require
all applicable earlier steps to pass and the exact confirmation shown for
the slot. Use `stop` at a step or result to keep a partial report. In an
interactive terminal, press Enter after typing `stop` during cancellable
device activity. Rig Check still offers the final rig guard when applicable.

Real runs write a working report and checkpoint to the same default folder
as the standalone app. The command prints the working report path. Keep the
original report, its companion `.state` file and its evidence together for
continuation. Use `report-show` to review the source. The continuation checks
the report and checkpoint before offering to revalidate the rig, then saves
the attempt in a separate report. Run `rig-check run` explicitly to start
fresh. The owner runs the first CLI check on the physical rig.
[#350](https://github.com/guirossibrum/VariaxWorkbench/issues/350)

### Device reads

[#349](https://github.com/guirossibrum/VariaxWorkbench/issues/349) covers
passive discovery, checked identity and Variax current settings.

```sh
variax-workbench device list --json
variax-workbench device status podxt --unit podxt:8-2.1 --json --yes
variax-workbench device status variax --json --yes
variax-workbench device read-current variax --json --yes
```

- `list` uses OS metadata. A PODxt Live row reports USB presence. Its Variax
  row reports a possible route through interface 1 until the guitar answers.
  Firmware and connected operations require checked identity and release.
- With a single bridge, `status --yes` checks the PODxt and then the linked
  guitar. A family selector scopes the result. When several units match,
  select the logical ID from `list`. The existing native routes can still
  decline verification on a rig with multiple PODxt Live attachments.
- `read-current variax` verifies the PODxt and Variax identities first, then
  reads the guitar's 192 bytes of current settings metadata. It publishes
  settings after both blocks arrive and the interface is returned. This is
  a working-buffer metadata snapshot, not a preset or library backup.
- Active commands default to No. `--yes` consents to the selected command's
  identity and read exchanges. Ctrl+C requests cancellation and lets the
  transport finish checked cleanup. A stopped command exits nonzero. In JSON
  mode, stdout contains the structured report and stderr contains the error
  summary. The session log records outcomes without settings or unit IDs.
- Passive discovery is available on Linux, with active Linux and macOS paths
  in USB builds. The owner runs the first physical check.

The combined Device Check settings step, PODxt current tone, complete Variax
program and library reads, backups, and editor-specific device reads stay
pending on #349 until their follow-up children are filed.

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
