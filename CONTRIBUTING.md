# Contributing to Variax Workbench

Thank you for helping. This guide is for anyone outside the maintainer team
who wants to report a problem, suggest a change, or send code.

## Start here

Read these in order before choosing where to make a change.

1. [README](README.md), including the [safety notice](README.md#safety).
2. The rest of this guide, starting with [reporting a bug or suggesting a change](#report-a-bug-or-suggest-a-change).
3. [Code guidelines](CODE_GUIDELINES.md).
4. [Product vision](docs/product-vision.md).
5. [Family architecture](docs/guides/architecture-families.md).
6. [App design](docs/design/app-design.md).
7. [Platform parity](docs/reference/platform-parity.md).
8. [Hardware gates](docs/hardware-gates.md) and the [current switch state](docs/switch-state.md).
9. [CLI coverage](docs/cli-coverage.md).

For rebuilding the offline reverse-engineering analysis, see the
[rebuild guide tracking issue #704](https://github.com/guirossibrum/VariaxWorkbench/issues/704).

You can contribute through GitHub issues and pull requests. `AGENTS.md`,
`docs/parallel-work.md` and AC are for the maintainer's AI lanes.

### How the app is designed

- One Rust app shares its code across Linux, macOS and Windows.
- Shared code owns formats, protocol exchanges, retry rules and editor workflows.
- Thin native connection adapters discover devices, select endpoints, open
  connections, handle I/O and release connections.
- Each device belongs to a family. Protocol modules live under
  [the device crate's family modules](crates/line6-devices/src/family/),
  editors under [the app's family modules](src/families/), and model data
  under [assets](assets/).
- Every device operation goes through its hardware gate and per-path switch.
  Only the project owner changes gate or switch settings.
- Every app action has a CLI equivalent through the typed action registry.

### Build a family tab

The [shared shell](src/app/shell/) owns the window, tabs, menus, Home, status
bar and connection window. Each family has its own tab or editor. Follow the
original app's layout and workflow using Workbench's styling. Use Workbench
1.75 for Variax 300/600, Line 6 Edit 3.06 with POD Farm 2 art for PODxt Live,
Workbench HD for Tyler Variax, and Spider V Remote for Spider V. When no
existing editor fits, give the new family a tab of its own.

Reuse [shared UI components](src/shared/ui/) and shell features such as editor
headers, status and close controls, unsaved-change prompts and Sync presentation.
Use the [app design](docs/design/app-design.md) for type, colour, spacing,
components and keyboard behaviour. Follow the [family and tab contract](docs/guides/architecture-families.md#family-and-tab-contract)
and get the owner's layout approval before building a new family tab.
Use typed action helpers for widgets so each action has a CLI equivalent
and a session log entry, as checked by the [GUI source guard](docs/cli-coverage.md#gui-source-guard).

### Contribute across operating systems

- Match the original Line 6 app first. For release 1.0 the references are
  Line 6 Edit 3.06 for PODxt Live and Variax Workbench 1.75 for Variax 300/600.
  Record any owner-approved departure in the
  [approved deviations register](docs/original-parity-audit.md#approved-deviations-from-the-originals).
- Implement each workflow once in shared code. Keep native connection code
  in the platform adapters.
- Run development tests offline with fake transports only.
- State what works natively on Linux, macOS and Windows and update the
  matching [platform parity row](docs/reference/platform-parity.md).
  Keep unsupported connection routes visible and label them unsupported.
- Keep vendor files and raw reverse-engineered material out of commits.
  Follow the [repository material rules](CODE_GUIDELINES.md#what-goes-into-the-repository-and-what-stays-out).
- Run the [code guideline checks](CODE_GUIDELINES.md#checks-before-every-pull-request)
  before opening a pull request.

### Coding best practices

[The ten rules](CODE_GUIDELINES.md#the-ten-rules) apply to every contribution.

1. Match the original editors for release 1.0.
2. Share one implementation when families do the same thing.
3. Keep OS-specific code in native adapters.
4. Send every device message through a session and its gate.
5. Keep automated tests off real devices.
6. Give every user action a CLI equivalent.
7. Log typed events and keep private data out.
8. Route coefficient calculations through the shared math boundary.
9. Protect user files and save new copies atomically without overwriting.
10. Commit only material the app uses.

Follow the [code guidelines](CODE_GUIDELINES.md#where-new-code-goes) for focused
modules, existing helpers, dead code, clear names and comments that explain why.
Add a [regression test](CODE_GUIDELINES.md#regression-tests) for every bug fix.
Run [format, Clippy and full offline checks](CODE_GUIDELINES.md#checks-before-every-pull-request).
Open one [small pull request per issue](CODE_GUIDELINES.md#contribution-paths)
and follow the [review level](CODE_GUIDELINES.md#review-levels) for the modules you touch.

### If you have other hardware

The maintainer tests on a Variax 600 and a PODxt Live. Under the owner's
December 1, 2026 decision, paths for other hardware ship open and labelled
untested on hardware after their changes merge and pass offline acceptance.
Writes and stores still follow the device's parity decisions. Check the
[current switch state](docs/switch-state.md) for the specific path.

When a test build and [test card](docs/test-cards/) are available for your
device, follow the card under the [safety notice](README.md#safety).
Report which steps you tried and export a redacted session log from
Diagnostics. See [session logs](docs/session-log.md). A failure is tracked
in a new issue.

### Where to start by device family

| Family | Documentation | Design | Code | GitHub issues |
| --- | --- | --- | --- | --- |
| Workbench HD / JTV | [Platform parity](docs/reference/platform-parity.md#workbench-hd-and-tyler-variax), [wire transactions](docs/reference/jtv-wire-transactions.md) | [Workbench HD](docs/design/workbench-hd-design.md) | [Protocol](crates/line6-devices/src/family/workbench_hd/), [editor](src/families/workbench_hd/) | [Backend #31](https://github.com/guirossibrum/VariaxWorkbench/issues/31), [identity #578](https://github.com/guirossibrum/VariaxWorkbench/issues/578), [read route #560](https://github.com/guirossibrum/VariaxWorkbench/issues/560), [send and store #604](https://github.com/guirossibrum/VariaxWorkbench/issues/604), [wire timing #505](https://github.com/guirossibrum/VariaxWorkbench/issues/505) |
| Variax 500/700 | [Platform parity](docs/reference/platform-parity.md#variax-500700) | [Variax editor](docs/design/app-design.md#variax) | [Protocol](crates/line6-devices/src/family/variax/), [editor](src/families/variax/) | See the issues linked from the parity rows |
| Variax Bass | [Family research](docs/research/variax-bass.md) | [Variax editor reference](docs/design/app-design.md#variax) | [Shared Variax protocol](crates/line6-devices/src/family/variax/), [Variax editor](src/families/variax/) | [Workbench #620](https://github.com/guirossibrum/VariaxWorkbench/issues/620) |
| Spider V30 | [Tab plan](docs/research/spider-v30-tab-plan.md) | [Spider V30](docs/design/spider-v30-design.md) | [Protocol](crates/line6-devices/src/family/spider_v/) | [Tab scope #311](https://github.com/guirossibrum/VariaxWorkbench/issues/311), [hardware test plan #700](https://github.com/guirossibrum/VariaxWorkbench/issues/700) |
| POD X3 | [Control matrix](docs/reference/pod-x3-control-matrix.md) | [Shared app design](docs/design/app-design.md) | [Protocol](crates/line6-devices/src/family/pod_x3/) | [Family tab #479](https://github.com/guirossibrum/VariaxWorkbench/issues/479) |
| POD HD500X | [Platform parity](docs/reference/platform-parity.md#pod-hd500x) | [POD HD500X](docs/design/app-design.md#pod-hd500x) | [Editor and reference code](src/families/hd500x/) | [Backend #32](https://github.com/guirossibrum/VariaxWorkbench/issues/32) |

For original Line 6 reference work, follow the [offline analysis guide](docs/guides/offline-analysis.md).

## Report a bug or suggest a change

1. Search the open issues first. If one matches, add to it.
2. Choose the relevant form in the [issue template chooser](https://github.com/guirossibrum/VariaxWorkbench/issues/new/choose).
   For a bug, describe the steps, what happened, and what you expected.
   Include the build, operating system, and device context. Say which
   details you could not verify.

   - Your operating system and the build number (see below).
   - The devices, their firmware versions, and how they connect. For an
     offline issue, say that no device was involved.
   - Any useful screenshots and the session log, if available.
3. If you know what the original Line 6 app does in the same situation, say
   so.
4. Ideas that change the original behaviour are welcome. They are labelled
   for after release 1.0 unless the project owner decides otherwise.

### Session log (for bug reports)

On Linux, macOS and Windows, Workbench writes each desktop session to
`Documents/Variax Workbench/log/` in `workbench-session-*.jsonl` files.
The CLI command `diagnostics logs` lists current logs and older sessions
still under `Documents/Rig Check/log/`. Owner and development builds record
full TRACE detail. Public packages (`VARIAX_LOG_PROFILE=v1`) record errors
and any linked recovery.

Go to **Help → Help → Diagnostics…**. Use **Open log folder** to find the
files or **Export session log…** to save all parts of the current session
as one file. Attach that `.jsonl` and include the build number from the
bottom-right corner of the app. The shareable log records typed actions and
outcomes and omits edited preset values, file paths and recovery files.
See the [session log reference](docs/session-log.md) for details.

## Submit code

Code is accepted only as a pull request against `master`, from a branch in
your fork. Code sent any other way is not reviewed. Nobody outside the
maintainer team pushes to this repository.

1. **Start from an issue.** Pick an open issue, or open one first, and
   comment that you are taking it. For a change to a shared module (review
   Level 1 in the [code guidelines](CODE_GUIDELINES.md#review-levels)),
   agree the approach on the issue with a maintainer before you code.
2. **Branch from current `master`** in your fork, one issue per branch.
3. **Follow the [code guidelines](CODE_GUIDELINES.md).** Put the change
   in the right layer, and add the
   [regression tests](CODE_GUIDELINES.md#regression-tests) it needs.
   Tests must never open a real device.
4. **Run the [required checks](CODE_GUIDELINES.md#checks-before-every-pull-request)** and fix every warning.
5. **Rebase on current `master`** so the pull request merges cleanly.
6. **Open the pull request against `master`.** Link the issue, and state:
   - what changed;
   - which original behaviour it matches (the original class or method,
     described in your own words), or the project owner's decision if it
     departs from the original;
   - the test counts before and after;
   - which operating system and devices you tried it on, if any.
7. **Review.** A maintainer reviews the exact head of the pull request
   against the issue's acceptance criteria and comments on the pull
   request. Push fixes to the same branch; the pull request updates.
8. **Merge.** When the review is clean, a maintainer merges the pull request
   onto current `master` and runs the full checks, including a native macOS
   build check. On a clean pass the change lands on `master` with your
   commits kept. The issue stays open while required hardware or other
   acceptance checks are pending.

### Session log

Instrument reachable actions and device operations using the
[session log rules](CODE_GUIDELINES.md#session-log-audit-rules).

### Changes that need the project owner's decision first

- Opening or closing a gate or switch constant.
- Adding an operating-system branch (`target_os`) in device workflow code.
- Any departure from the original app's behaviour, messages or sound.

## Questions

Ask on the issue you are working on. Keep discussion of a change on its
issue or pull request so the decision is recorded with it.
