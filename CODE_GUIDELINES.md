# Code guidelines

Variax Workbench is one Rust app for several Line 6 devices. Anything two
devices do alike lives in shared code. Anything only one device does lives
in its family module. Anything only one operating system does lives in a
native connection adapter. Every message to a device goes through one
session and a named gate, and release 1.0 copies the original Line 6 apps
exactly.

This guide is for contributors. How to report a problem or open a pull
request is in [CONTRIBUTING.md](CONTRIBUTING.md). `master` is the main
branch, and every pull request targets it.

## Code layers

| Layer | Shared by all devices | Variax 300/600 | PODxt Live | HD500X |
| --- | --- | --- | --- | --- |
| App shell | Window, header, tabs, Home, connection window, menus, preferences, help. Devices are registered once in `FAMILIES` and `DEVICE_PROFILES` and reached through the `ProductFamily` trait. `src/app`, `src/gui.rs` | | | |
| Editor parts | Documents, open and save, IFF chunks, live working-buffer audition, file picker, Undo/Redo/Revert history, widgets. `src/shared` | Bodies, pickups, tuning, Follow selector, live edits, Sync, guitar library. `src/families/variax` | Amp, effects, channels, Tone Locker, tuner, live controls, session drafts. `src/families/podxt` | Offline files only. `src/families/hd500x` |
| Sound engine | Math boundary: every sin, cos, log and pow goes through it. `src/math` | Coefficient renderer: body, pickups and tuning to the numbers the guitar plays. `src/body`, `pickup`, `dsp`, `host` | Not needed: the PODxt computes its own sound | Not needed |
| Device protocol (`crates/line6-devices`) | `Session<L: Link>`, gates, identity, backup format: the only path from a request to a device. | `family/variax`: program, differences, reads, store, DSP bypass, Follow | `family/podxt`: tone reads and writes, channels, packs, store, backup | Not implemented |
| Native adapters (the only per-OS code) | One `Link` trait; routes report what they can do (`RouteClass`). `transport/` | USB (libusb and macOS native), Linux and macOS | ALSA raw MIDI, Linux | WinMM, Windows (offline for now) |
| Front ends | GUI, CLI, Rig Check, Device check and session log call the same family operations, gates, confirmations and logging. `src/cli*`, `src/rig_check`, `src/session_log` | | | |

Decided and in progress:

- **Route capabilities replace OS branches (#442).** Adapters report
  capabilities, and device workflows lose their `target_os` branches with no
  behaviour change. Merged as a whole once tested on Linux and macOS
  hardware.
- **One session patch manager (#453).** It mirrors Line 6's shared
  `L6PatchManager`: slot sync state, per-slot session edits, Program Change or
  edit-buffer send, and the list of unsaved items, with per-family adapters.
  It sends the same bytes on the wire.
- **One header for every tab (#455).** Title and shared commands in one place
  and order everywhere; family commands in one fixed slot.

## The ten rules

1. **Release 1.0 copies the originals.** Match Line 6 Edit 3.06 for the
   PODxt Live and Variax Workbench 1.75 for the Variax: workflows, prompts,
   operation order, messages per action, timing and Sync semantics. Only the
   USB connection, transfer, drivers and OS integration may differ. Any other
   departure needs the project owner's decision, recorded on the issue. Cite
   the original class and method and describe it in your own words. Don't add
   checks, retries or branches the original doesn't have.
2. **Two devices doing the same thing share one implementation.** Write it
   once in `src/shared` or the crate's shared modules, against a trait. Each
   family implements the trait, and the compiler rejects a family that
   doesn't. Examples: `History` serves Undo/Redo/Revert in every editor;
   backup file checks live once in `backup.rs`.
3. **Operating-system differences stay in native adapters.** Discovery,
   endpoint choice, open, I/O and checked release belong to the adapter, which
   reports what the route can do. Editors, CLI, Rig Check and detection ask for
   capabilities and never test `target_os`. Don't add new `target_os` branches
   in device workflows.
4. **Every device message goes through a session and a gate.** Each device
   path names its gate and runs through `run_if_unlocked`. Each send path has
   its own compile-time constant, and one constant closes it again. There is
   no environment, CLI, GUI or test override. Only the project owner opens or
   closes a gate or switch; a pull request that changes one is not merged
   without that decision.
5. **Tests never touch real devices.** Automated tests and CI never open USB,
   MIDI or audio, and never read real `/proc` or `/sys`. Use fake transports,
   captured data and CPU emulation. Every device change ships with
   fake-transport transcripts showing the exact bytes and order.
6. **Every user action has a CLI twin.** Wire egui input through typed action
   helpers. Register each new action in the shared registry with its CLI
   command, help and offline coverage ([CLI coverage](docs/cli-coverage.md)). The
   CLI reuses the GUI's family operations, gates, consent and logging.
   Destructive CLI actions need explicit confirmation flags.
7. **Everything is logged as a typed event.** Actions, transport steps,
   connection states and timed checks go to the JSONL session log with stable
   names, so a run on real hardware can be diagnosed afterwards from the log
   alone. Keep private data out of the log, and add new events to
   [the session log reference](docs/session-log.md). The levels and what
   must be logged are in [Session log (audit) rules](#session-log-audit-rules);
   they change for V1.
8. **All math goes through the math boundary.** Coefficient code calls
   `engine_*` functions only. The build picks the profile; the renderer's code
   is the same in every package. Never rely on the host OS's transcendental
   math as a compatibility contract.
9. **User files are never lost.** Preserve originals. New copies use atomic,
   non-overwriting saves. The editor's Save may replace the file the user
   opened, through a temporary file and rename. Save never writes into
   backups, logs, captures, vendor archives or firmware. Report partial
   captures as partial.
10. **Only what the app uses is committed.** Artwork and model data the app
    needs to run are in the repository, converted where needed, with source
    product, version and path recorded in a `SOURCES.md`
    ([UI art](assets/ui/SOURCES.md), [Variax models](assets/variax-models/SOURCES.md)).
    Decompiled code, disassembly, installers, firmware, captures and user
    data stay local and ignored. Firmware installation is out of scope. See
    [What goes into the repository](#what-goes-into-the-repository-and-what-stays-out).

## How the original apps were studied

Variax Workbench rebuilds the original Line 6 applications in Rust. To match
them exactly, the maintainers studied the originals offline, without running
them against any device:

- **Installers were extracted, never run.** The Windows and macOS installers
  of Variax Workbench 1.75, Line 6 Edit 3.06 and related Line 6 software were
  unpacked to read their files. Installer scripts were read, not executed.
- **Java code was decompiled with CFR.** Workbench 1.75 and Line 6 Edit are
  mostly Java. Decompiling them shows the workflows, prompts, message formats,
  operation order and timing, for example the shared `L6PatchManager` and
  `L6VariaxPatchManager`.
- **Native code was analysed with Ghidra.** The native libraries, such as the
  Variax coefficient engine and the USB and MIDI drivers, were disassembled
  and analysed with Ghidra.
- **The original sound engine is the reference.** The original coefficient
  library runs offline under CPU emulation (Unicorn). The Rust renderer is
  compared with its output byte for byte (see [Sound comes first](#sound-comes-first)).
- **Firmware was read, not installed.** Firmware images from Line 6's release
  downloads were read statically to understand device messages.

The Rust code is written for this app. Where it follows an original
behaviour, a comment or the issue names the original class or method and
describes the behaviour in your own words. Nothing is copied or translated
line by line, and no copy protection or licence check is bypassed.

Follow the [offline analysis guide](docs/guides/offline-analysis.md) to rebuild the local reference files.

### What goes into the repository and what stays out

**In the repository: what the app needs to build and run.** The artwork,
model data and reference tables the app uses are committed, so anyone can
build the full app from GitHub. They are taken from the original apps, kept
only where the app uses them, converted where needed, and each one is
recorded with its source product, version, archive path and SHA-256 in a
`SOURCES.md`:

| Folder | Contents | Sources |
| --- | --- | --- |
| `assets/ui/` | UI artwork: amp and effect images, guitar bodies and pickups, fretboard, product icons, help images | [`assets/ui/SOURCES.md`](assets/ui/SOURCES.md) |
| `assets/variax-models/` | Variax body, pickup and special-model data, converted to the app's own format | [`assets/variax-models/SOURCES.md`](assets/variax-models/SOURCES.md) |
| `assets/model-ui.json` | Model names and layout data for the editors | |

To add artwork or model data, add only the files the app uses, in the folder
above, with a `SOURCES.md` line for each, in the same pull request as the
code that uses them.

**Out of the repository: the material used to study the originals.**
Decompiled source, disassembly, Ghidra projects or exports, installers and
complete extractions, firmware images, USB or MIDI captures, and user data
are never committed or attached to issues. This also covers bulk image dumps
that the app doesn't use. A pull request that adds any of it is closed, and
the material is removed from the branch.

If you study the originals yourself, keep that material in folders that
`.gitignore` already excludes:

| Folder | For |
| --- | --- |
| `analysis/` | Decompiled code, extracted installers, firmware, captures, reports |
| `vendor/` | Original packages and downloads |
| `.tools/` | Local tools such as Ghidra and decompilers |
| `assets/original-ui/` | Your local working copy of extracted artwork, before choosing what the app uses |
| `backups/` | Server backup: non-rebuildable, non-publishable originals, analysis, device data and evidence only |

If you need another local folder, add it to `.gitignore` first, in its own
commit, before anything goes into it. Run `git status` before every commit
and check that none of this material is staged.

## Where new code goes

- Keep modules small and give each one a single responsibility.
- Remove dead or unreachable code.
- Reuse existing helpers before adding one.
- Use clear names and reserve comments for why the code works that way.

| You are adding | Put it in | Not in |
| --- | --- | --- |
| Behaviour two families share (undo, slot sync, file save, header command) | `src/shared` or the crate's shared modules, behind a trait | A copy in each family |
| A device message or read | `crates/line6-devices/src/family/<family>`, sent through `Session` with its gate | The editor or the shell |
| Something only one OS needs (claim order, interrupt arming, driver release) | The native adapter under `transport/`, exposed as a route capability | `#[cfg(target_os)]` in an editor, CLI, Rig Check or detection |
| A screen control | The family editor, through a typed action, with its CLI twin and log event | A raw egui widget call |
| A command in the header | The family's `actions` hook; shared commands stay in the shell in one order | A family-specific branch in the shell header |
| A new switch for a send or store | A compile-time constant next to its path, read by `run_if_unlocked` | An environment variable or preference |
| Art or model data from a Line 6 app | `assets/ui/` or the model data, with a `SOURCES.md` line | The raw extracted file |

## Review levels

The more devices a module touches, the stricter the review. Most code is
organised by device family, but about half of it is shared: the shell,
detection, the shared editor parts, the CLI, Rig Check, the session log and
the device session. The USB adapter is shared too, because the PODxt Live and
the Variax both use it. A change there can break a device that already
works. So the review level follows the module, not the size of the change. A
pull request is reviewed at the highest level of any file it touches.

| Level | Covers | Required |
| --- | --- | --- |
| **1, strictest: shared modules** | Device session, gates, identity, backup format; native adapters; shell, detection, connection window, sync order; `src/shared`, session log, math boundary; the shared parts of the CLI and Rig Check; the Variax renderer and model bundle, because they are the sound | Agreed on the issue with a maintainer before coding. Every approved device's transcripts and layout tests unchanged. Linux and macOS fake routes both covered. The project owner's review, and a hardware check on Linux and macOS before the issue closes. |
| **2: approved device families** | Variax 300/600 (`src/families/variax`, `family/variax`); PODxt Live (`src/families/podxt`, `family/podxt`); their device-specific CLI and Rig Check steps | The original app cited for every behaviour change. Fake-transport transcripts for each action touched. No file of another family changed. Confirmed on that device's hardware before the issue closes. |
| **3: new or offline families** | HD500X (offline) and any new family, in their own modules | Free to iterate inside the family. Outside it, only the registry entries (`FAMILIES`, `DEVICE_PROFILES`) may change. Every write stays switched off until the project owner opens it. A change the family needs in a shared module is a separate Level 1 pull request. |

A new device must never be the reason an approved one breaks.

## Supported devices

**Approved** means confirmed on real hardware; its family is reviewed at
Level 2. **Supported, untested** means the code is in the app but nobody has
confirmed it on the device yet; reports are welcome. **Offline** means files
only, with no connection.

### Devices and interfaces

| Device | Role | Status | Systems |
| --- | --- | --- | --- |
| PODxt Live (`0e41:4650`) | Modelling device, and the USB interface for a Variax plugged into it | Approved on Linux (firmware 3.01). macOS: one owner library-sync session (Build 778), not full acceptance | Linux, macOS |
| Variax USB Interface (`0e41:534d`) | USB interface for a Variax, without a POD | Supported, untested | Linux, macOS |
| POD HD500X | Modelling device | Offline | All |

Windows packages are offline only for now.

### Guitars

| Guitar | Through | Status |
| --- | --- | --- |
| Variax 300/600 | PODxt Live | Approved (firmware 3.10) |
| Variax 300/600 | Variax USB Interface | Supported, untested |
| Variax 300/600 | None (files) | Offline editing |
| Variax 500/700, Variax Acoustic, JTV models | — | Not supported yet |

Adding a guitar is a new family or model set. Never assume another Variax's
formats or firmware match the 300/600.

## What starts when the app opens

Most contributions plug into one of these steps.

1. **Shell and registry.** The window opens and reads `FAMILIES` and
   `DEVICE_PROFILES` (`src/app/registry.rs`). The Variax model bundle is built
   into the binary (`src/host/embedded_models.rs`).
2. **Detection scan.** The detection service lists USB devices (about once a
   second on Linux, every 500 ms on macOS) and matches each profile: `Automatic`, `ViaBridge` (a device
   reached through another) or `Manual` (`src/app/detection`).
3. **Identity check.** The native adapter opens the route and asks the device
   who it is. A card appears in the connection window.
4. **Library sync.** With consent, each library downloads in a fixed order:
   the PODxt Live first, then a guitar linked through it
   (`src/app/shell/connection_inventory.rs`).
5. **Editor tab.** The family's editor opens on the downloaded library through
   `ProductFamily`.
6. **Listening.** Follow listeners pick up changes made on the device, and
   timed checks confirm the device is still there.

## Contribution paths

Keep each pull request small and tied to one issue. Agree on how to deliver larger changes on the issue.

Every path ends the same way: a pull request against `master`, linked to its
issue, carrying the proof listed for that path.

| Path | Where it touches | Flexible | Proof |
| --- | --- | --- | --- |
| **Bug fix**: something differs from the original app, crashes or loses data | Usually one layer. Find it from the session log; event names map to modules. Fix it where the cause is, not where it shows. | How you fix it inside the module, error text, log detail, internal structure | A test that fails before and passes after. For device bugs, a fake-transport transcript of the original's bytes and order. The log excerpt on the issue. |
| **Improvement**: faster, clearer, more convenient, or a feature the originals lack | Mostly the editor and shared UI. If two families benefit, build it shared (rule 2). | Layout, look, shortcuts, CLI, diagnostics, anything that sends the same messages as the original. Changes to what is sent wait for after 1.0 unless the project owner decides. | Layout tests at the supported window sizes, CLI twin and log events, and a note on the issue of any departure from the original with the project owner's decision. |
| **New connection interface**: a new way to reach a supported device, like the Variax USB Interface | A native adapter in `transport/`, its USB id in `src/device_probe.rs`, one `DEVICE_PROFILES` entry, identity handling and the capabilities it reports. The editor stays as it is. | Everything inside the adapter: driver handling, claim order, polling, recovery, per-OS code | Fake-transport tests per OS, the same family messages as the existing route, CLI device listing, packaging rules (for example the udev rule), and "hardware untested" shown until someone tests it. |
| **New modelling device**: another Line 6 family, such as an HD500X live connection, another POD or a JTV guitar | Every layer except the shell: a protocol module with gates, formats, an editor implementing `ProductFamily`, a registry entry and discovery, and an adapter if the connection is new | The editor's layout within the shared design. The order you build it in: offline files, then reading, then live edits, then stores. | Parity with that device's own Line 6 editor, written down per action. Each write path gets its own switch, closed until the project owner opens it. Never assume another family's formats. |
| **Variax guitar models**: bodies, pickups and special models, or another Variax guitar | The model bundle in `assets/variax-models/` with its `SOURCES.md`, the renderer (`src/body`, `pickup`, `dsp`, `host`), the editor's model catalogue, and body artwork in `assets/ui/` | Names, artwork and how models are grouped in the editor. Nothing about the numbers a model produces. | Model data from a source you may use, converted and recorded. Renders byte for byte equal to the original engine. Locked data (for example Workbench HD's protected model files) is not used: no DRM is bypassed. |

### Adding a device family

1. A protocol module under `crates/line6-devices/src/family/`, with its
   messages, gates and fake-transport tests.
2. Model and file formats in the app's own format, with sources recorded.
3. An editor under `src/families/` implementing `ProductFamily`, built from
   `src/shared` parts.
4. One entry in `FAMILIES` and its discovery in `DEVICE_PROFILES`.
5. A native adapter only if the device needs a new connection, reporting its
   capabilities.
6. CLI coverage, session log events and [status](docs/status.md) entries.

See also [product families and application shell](docs/guides/architecture-families.md)
and the [product vision](docs/product-vision.md).

## Sound comes first

A Variax preset is a set of DSP coefficients computed on the computer. The
Rust renderer matches the original Workbench 1.75 engine byte for byte on all
60 factory programs ([factory program parity](docs/research/factory-program-parity.md)), and
that match is the bar for every change to bodies, pickups, tuning or the
math. Run the factory parity and host render tests
([`tests/integration/host_render.rs`](tests/integration/host_render.rs)) for any renderer or model
change. A change that moves one byte of output is a sound change and needs
the project owner's decision, however small.

The build chooses one math profile for the whole app: `pinned-glibc-corpus-v1`
(a built-in exact copy) for the Linux and macOS USB builds, and
`software-wide-v1` for the offline macOS and Windows packages. Each package
records its profile in its verification file ([release builds](docs/release-build.md)).

For the PODxt Live the device computes the sound; parity there means sending
the same parameter values and edit buffers as Line 6 Edit.

| Fixed until after 1.0 | Yours to decide |
| --- | --- |
| Bytes on the wire, per action | Connection, driver and OS integration |
| Order of operations and timing filters | Internal structure and refactoring |
| Prompts, and Sync or store behaviour | Layout and look within the shared design |
| Coefficient output and file formats | Logging, CLI, diagnostics and Rig Check |
| Gate and switch constants | Performance that keeps the same output |

## Regression tests

Tests are how a change proves it didn't break what already works. The
existing tests are the record of approved behaviour: a pull request adds to
them and never weakens them.

- **Every bug fix adds a test.** The test fails on `master` and passes with
  the fix. Name it after the behaviour, not the issue number, and mention the
  issue in a comment.
- **Device messages are pinned as transcripts.** For each action touched, a
  fake transport scripts the device's replies and asserts the exact bytes
  sent, in order. Pin the current transcript before moving code, so a
  refactor proves it sends the same.
- **One script, both systems.** Anything that depends on the connection runs
  the same scripted replies through a Linux route and a macOS route and
  asserts the same writes, or today's documented difference.
- **Sound is compared to the byte.** Renderer, model or math changes keep the
  factory parity and host render tests exact, and the randomised math profile
  test ([`tests/integration/randomized_math_profiles.rs`](tests/integration/randomized_math_profiles.rs))
  green.
- **Screens are measured.** Layout changes assert widget positions at the
  supported window sizes, in every tab they appear in. New controls update
  the GUI and CLI parity list ([`tests/integration/gui_cli_parity.rs`](tests/integration/gui_cli_parity.rs)).
- **Files round-trip.** Format changes read and write test files and compare
  them byte for byte. Fixtures are generated or self-made; vendor files are
  never committed (rule 10).
- **Never loosen a test to pass.** Don't delete, `#[ignore]` or relax an
  existing assertion to make a change pass. If an expected transcript or
  value must change, the pull request says why and which original behaviour
  it now matches.
- **Deterministic and offline.** No device, no network, no real `/proc` or
  `/sys`, and no dependence on the machine's speed. Unit tests sit beside
  their module in `tests.rs`; end-to-end tests go in `tests/`, with fixtures
  in `tests/fixtures`.

## Session log (audit) rules

The session log is the app's audit trail. When someone runs a build on real
hardware, the log is how a problem is diagnosed afterwards without the
device, so code that a user or a device can reach must leave a record. The
format and the full event reference are in [the session log
reference](docs/session-log.md).

> **These rules apply until release 1.0 and will change for V1.** Before 1.0,
> development and owner builds record everything from TRACE up. Public V1
> packages (`VARIAX_LOG_PROFILE=v1`) record only ERROR and CRITICAL by
> default, and the audit rules will be revised for V1. Check this section
> again when V1 work starts.

### Levels

| Level | Use it for | Examples |
| --- | --- | --- |
| TRACE | Every user action, and routine transport detail | Button, shortcut, menu and dialog decisions; widget value changes; each send and poll |
| DEBUG | Internal detail useful only while developing | Scan cycles, intermediate state |
| INFO | Milestones that explain what happened in a run | Identity sent, library sweep and preset return, successful checked release, retry scheduled, Rig Check consent and Run |
| WARN | Something went wrong but the app recovered or stopped safely | A connection release took too long (`release_hung`), a Device check step stopped |
| ERROR | A failure the user sees or data that may be lost | Save failed, log queue overflow (`queue_overflow`) or size limit (`size_limit`) |
| CRITICAL | The app cannot continue safely | Reserved; use only with a maintainer's agreement |

### What must be logged

| Code | Record | Category |
| --- | --- | --- |
| Every user action: button, shortcut, menu item, dialog decision, widget value change | One typed event through the typed action helpers, with a disposition: `accepted`, `queued`, `coalesced`, `blocked`, `cancelled`, `applied`, `failed` or `no_op` | `ui` |
| Every device operation entry point (read, live edit, store, sync, backup, identity, presence check) | An operation ID for the whole action, with a child operation for each step | `connection`, `transport` |
| Every device message | Each send, matched reply, rejected or incomplete reply, timeout and retry, with request and reply kinds, route and sequence | `transport` |
| Every gate or switch refusal | Recorded before anything is written to the device | `transport` |
| Every checked release of a device connection | Success, failure or hang | `connection` |
| Connection and presence changes | Detected, verified, unverified, lost, reconnected, sync order | `connection`, `timed_check` |
| File open, save, export and picker outcomes | The decision and the result, with failure at WARN or ERROR | `ui`, `operation_finished` |

### Rules

- **Log through the typed vocabulary.** Add new events to the typed action
  and control enums and to [the session log reference](docs/session-log.md),
  never as free text. The GUI source guard flags raw widget calls that skip
  it.
- **One operation per user action.** A user action and every device step it
  causes share one operation ID, so a run can be followed from the click to
  the last byte.
- **Logging never changes behaviour.** It adds no device requests, no
  retries and no waits.
- **Keep private data out.** No preset, tone or bank names, file paths, typed
  text, serial numbers or other user data. Log bounded values (indices,
  counts, old and new control values) instead.
- **Test it.** Every new action or device path has a test that checks its log
  records, including the WARN filter for failures.

## Library backups

Offer each supported device family a library backup on first verified connection
with Yes focused and a Skip choice. Remember the choice and log the offer and
decision. Device Check and the CLI can back up later. Store actions use their
existing consent, destination confirmation, gates, and checked release. A
library backup is optional under [#470](https://github.com/guirossibrum/VariaxWorkbench/issues/470).
Diagnostic test cards and explicit recovery actions still specify their inputs.

## Documentation

- Do not restate a compile-time switch as open or closed; link to the
  [switch page](docs/switch-state.md).
- Add a section to the existing page before adding a file. Do not add a
  `docs/` root file without a row in `docs/README.md`.
- Put a new test card in `docs/test-cards/` unless a source file already
  includes the path you are editing.
- Keep the steps for a script in that script or in the one page the script
  names.

## Checks before every pull request

| Check | Who |
| --- | --- |
| `cargo fmt --all -- --check` | You |
| `cargo clippy --all-features --all-targets -- -D warnings` | You |
| `cargo test --all-features` | You |
| The same clippy and test runs in `crates/line6-devices` and `tools/variax-probe` | You |
| GUI-only build: `cargo check --no-default-features --features gui --all-targets` | You |
| Packaging tests (Linux, macOS, Windows) | Maintainers |
| Native macOS aarch64 check of binaries and tests | Maintainers |

Run the full test suite offline. Tests never open USB or MIDI and never need the guitar.
