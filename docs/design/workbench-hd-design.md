# Workbench HD tab design

Design for [#476](https://github.com/guirossibrum/VariaxWorkbench/issues/476).
No family code is added here. The reference is Workbench HD 2.15 and Tyler
Variax firmware 2.23. This page uses the
[inventory](../reference/workbench-hd-inventory.md),
[program math](../research/jtv-program-math.md) (#504),
[wire transactions](../reference/jtv-wire-transactions.md) (#505),
[handler emulation](../research/jtv-handler-emulation.md) (#506), and the
[capability matrix](../reference/jtv-capabilities.md) (#507).

## Decisions

The owner comment on #476 (2026-12-01) changes two rules in the issue body.

Device paths ship open, labelled untested on hardware, after offline
acceptance. The owner tests the PODxt Live and the Variax 600. This replaces
the closed compile-time switch. A store or a write still waits until its
parity row is Match or an approved deviation. This page adds no switch. The
generated list remains [switch-state.md](../switch-state.md).

The POD HD500X editor tab moves to
[#477](https://github.com/guirossibrum/VariaxWorkbench/issues/477), POD HD
Edit from POD HD500X Edit 2.27. This design adds Workbench HD. It leaves
`src/families/hd500x/`, `src/cli/hd500x.rs`, and `src/cli/session/hd500x.rs`
in the tree.

#504, #505, and #507 are merged. The merged #506 page runs `0x21` reads and
`0x61` stores. A partial `0x43` stops before `0x71`. An all-zero `0x43`
returns `0x71` and does not program flash. A partial apply is unfinished.

USB, drivers, and OS integration may differ under #389. That allowance is
not a functional departure.

## Tab and registration

Visible editors are `FAMILIES` in `src/app/registry.rs`. The shell builds
tabs from `ProductFamily` in `src/app/shell/tabs.rs`. Home is
`ShellAction::Home` in `src/app/shell/mod.rs`.

Add `src/families/workbench_hd/editor/mod.rs` with id `workbench-hd`, title
`Workbench HD`, and extensions `whd`, `bnk`, and `bun`. `src/gui.rs` points
a `workbench_hd_panel` module at that file.

`FAMILIES` gains that family and drops `&hd500x_panel::FAMILY`. The same
change drops the HD500X row from `DEVICE_PROFILES`. The registry test
requires every discovery family to be a visible editor. #477 registers the
POD HD Edit tab later. Until then the HD500X CLI profile has no tab.

The Variax 300/600 profile already discovers `VARIAX_USB_INTERFACE`
(`0e41:534d`) in `src/app/registry.rs`. Workbench HD keeps a separate
profile. It sends guitar traffic only after MIDI product `0x70005`.
Opening a file does not need a device. `claims` accepts `WB2P`, `WB2K`, and
`WB2B`. It rejects `H5EP`.

`OnPrefs` returns immediately, so there is no preferences dialog. Window
position stays in `src/app/shell/window.rs`.

## Route capabilities

`RouteClass::capabilities` in
`crates/line6-devices/src/session/route_caps.rs` answers 300/600 and PODxt
workflows. Workbench HD adds `WorkbenchHdCaps` on that same query. Callers
ask the route and do not branch on the OS. HD code leaves `library_sync`,
`variax_follow`, and `podxt_follow` on those older workflows.

| Host | Recognition | Long SysEx | Program | Incoming voice | Extra version floor |
| --- | --- | --- | --- | --- | --- |
| Variax USB Interface, first | VID `0x0E41`, PID `0x534D`, MIDI `0x700001` | one shot | `0xC0` | `0xB0` and `0xC0` | none |
| POD HD500, HD Pro, HD500X, HD Pro X | PIDs `0x414D`, `0x4157`, `0x4159`, `0x415A`, and a port name containing `POD HD` | slices of `0x200` once the message reaches `0x201`, then 5 ms | `0xC0` | `0xB0` and `0xC0` | `L6Version >= 0x0200006A` |
| Helix, Helix LT, Helix Rack | a port name containing `Helix`; LT and Rack have no separate id | the same slices | `0xCF` | `0xBF` and `0xCF` only | none from the Helix flag |

Every host still requires product `0x70005` and guitar floor `0x01990070`.
A name containing both substrings sets both flags. Whether a real port
does that, and whether the interface has its own firmware compare, is
unverified.

`LinuxVariaxUsbInterface` and `MacVariaxUsbInterface` already open PID
`0x534D` in `crates/line6-devices/src/transport/usb/variax_interface.rs`.
The open can be shared.
The guitar bytes stay on the HD session. POD HD and Helix need classes
`PodHdVdi` and `HelixVdi`. The PID chooses the box. The name flag chooses
the bytes. POD HD500X in this table is a guitar host. Its editor is #477.

Only the USB Interface has endpoints `0x01` and `0x82` in the wire page.
POD HD and Helix hand the slice to CoreMIDI or WinMM and add no VDI header.
CoreMIDI waits 30,000 ms. WinMM waits `((length + 2) / 3) * 2` ms. The
adapter records that wait. `WindowsWinMm` stays the unsupported 300/600
class. PODxt and POD X3 are watched and are not rows here.

## Models

JTV, Variax Standard, and Shuriken are one MIDI product, `0x70005`. The
model byte is the low byte stored from the `0x18` reply. Device Info
labels, from #507: bytes 0, 3, and any other byte say JTV-59; byte 1 says
JTV-69; byte 2 says JTV-89; byte 4 says JTV-89F; byte 5 says Variax
Standard; byte 6 says Shuriken Variax SR270; byte 7 says Shuriken Variax
SR250. Byte 3 has its own arm and still says JTV-59. Handbook names such
as JTV-59P are not further bytes.

That byte selects knob names, bank names, the firmware tuning directory,
and the coefficient base. It does not select another preset length. #504
builds one 1,092-word program for every model from a body asset, three
pickups, encoded parameters, and a name. `WB2Base.ast` holds 24 bodies and
34 pickups. Which of those 58 names a given byte may load is unverified.
#506 executed one firmware image. The editor shows the label, selects the
tables, and edits that one document.

## Action map

Home, the shell (`src/app/shell/`), the session log (`src/session_log/`),
and the CLI registry (`src/cli_actions.rs`, `commands.rs`, `inventory.rs`)
wrap every row. Tone Locker (`src/families/podxt/editor/locker.rs`) has no
inventory action and stays on the PODxt tab. Variax Sync
(`src/families/variax/editor/device_sync.rs`) is the 1.75 command. HD has
no Sync title, so H10–H13 do not call it.

| ID | Shared code | New family code, and why |
| --- | --- | --- |
| H01 Detect | `src/shared/ui/connections/` | USB MIDI, then OS MIDI, then `0x2A` and `0x18`. |
| H02 Host flags | the route query above | The three host rows. |
| H03 Ping | | `PingGuitar`, no SysEx. The caller is unverified. |
| H04 Sleep | | `SleepMode`. Its body is unverified, so no bytes are invented. |
| H05 Select a preset | `src/shared/session_patch.rs` for a synchronized program change | Status and `(bank * 5 + slot) & 0x7F` come from the route. |
| H06 Tone follow | a session-log event | Incoming `0x4F` writes BODY index 5. The 300/600 Follow module uses CC 79. |
| H07 On-screen edits | `src/shared/history.rs`; `src/shared/ui/` where the gesture matches | The 1,092-word document. Per-control live opcodes are unverified. |
| H08 Send edit buffer | | One `0x43`. The partial apply in #506 is unfinished. |
| H09 Request edit buffer | | `0x44` below the floor, otherwise four `0x21` chunks. |
| H10 Download selected | the list selection | HD `SyncPresets`, a transfer helper. |
| H11 Download all | | Twelve banks of five, then that helper. |
| H12 Upload selected | | `CommitPresets`: `0x43`, then `0x61`. |
| H13 Upload all | | A backup file, then twelve by five. |
| H14 Progress | a shell dialog | Progress events. Cancel's effect is unverified. |
| H15 String levels | | `0x57`, `0x54`, and `0x56`. The 1.75 string-volume procedure is a different encoding. |
| H16 Alternate tunings | | `0x3D` and `0x1B`, plus the model-byte knob table. |
| H17 Pitch FX | | No shared module. Opcode bytes are unverified. |
| H18 Tuning display | `src/shared/ui/tuning_panel.rs` once the unit is known | `LIST/TUNE` and `ALTT`. The unit is unverified, so the binding waits. |
| H19 Open and save | `src/shared/document.rs`, `file.rs`, `iff.rs`, `picker.rs` | `WB2P`, `WB2K`, and `WB2B`. |
| H20 Copy, paste, undo | `src/shared/history.rs` | The clipboard holds a `WB2P`. Paste does not send. Select All is the list. |
| H21 Help and About | `src/app/editor_help.rs` and shell About | The bundled PDF. The online URL is unverified. |
| H22 Preferences | `src/app/shell/window.rs` | No dialog. Other preference keys stay beside the family. |
| H23 Device Info | | The #507 label and image id. Picture files belong to #474. |
| H24 Error dialogs | the session log | `EMDB`, `EMDP`, and `ESLG`. The producers are unverified. |
| H25 Extract all models | | No English menu title was recovered. Deferred. |
| H26 Startup files | the IFF reader | Factory bundle, last-guitar bundle, and `AltTunings.dat`. |
| H27 Backup name | the editor's atomic replace | The dated `.bun` name. |

## Draft implementation issues

The Gatekeeper files these after owner approval. Each issue stays in the
new family plus the shared files named above. Tests stay offline. A device
issue uses a fake transport and checks byte order. Upload and store help,
and their session-log lines, say untested on hardware.

1. **WB2 preset reader.** Parse `PINF`, `PARM`, and `INAM` for one
   `FORM/WB2P`. A synthetic bundle yields 60 presets. A bad size fails.
   The factory file stays out of git.
2. **Bank and bundle.** Parse `WB2K` and `WB2B` as 12 banks of 5. Round-trip
   a synthetic bundle.
3. **Tuning stream.** Parse and write `LIST/TUNE`: six `STRG` records, slot
   `i` to `ALTT` index `i + 1`. An out-of-range slot fails.
4. **Program document.** Build the 1,092-word image for one ordinary factory
   preset and one whose body already has `0x80010`. The model byte does not
   change the writer.
5. **Tab registration.** Register `workbench-hd`, drop the HD500X tab and
   its discovery row, and leave the HD500X modules on disk. Home still
   opens. `claims` rejects `H5EP`.
6. **Offline editor.** Edit the document from issue 4. Undo, Redo, and
   Revert use `History`. No send function is linked.
7. **Model byte.** A fixture byte selects the Device Info label, knob
   table, and bank table. Bytes 5, 6, and 7 take Standard and Shuriken.
   Byte 3 stays JTV-59.
8. **Open and save.** Open, Save As, bank, and bundle commands use the
   shared picker and an atomic replace.
9. **Librarian list.** Show 12 by 5, select, Select All, copy, and paste
   inside the list. Paste does not call `0x43`.
10. **Startup and backup file.** Load the factory bundle locally and write
    the last-guitar bundle and the dated backup name.
11. **Route caps and fakes.** Three fakes return the interface, POD HD, and
    Helix rows. A long buffer is one send on the interface and `0x200`
    slices on the other two.
12. **Identity and program change.** The fake returns `0x70005`, then
    `0x2A` and `0x18`. A slot sends `(bank * 5 + slot) & 0x7F` with `0xC0`
    or `0xCF`. A missing `0x70005` sends neither identity message.
13. **Reads.** Below `0x0200006A`, one `0x44` with program `0x7F`. At or
    above it, four `0x21` chunks. Only the POD HD route adds that floor.
14. **Edit buffer and store.** One `0x43` for the edit buffer. A store
    sends `0x61` only after a non-negative `0x43`, then waits on `0x71`.
    It does not claim the partial `0x43` apply #506 stopped early.
15. **String levels and alt tuning.** Dialogs follow the inventory. The
    transcript uses the `0x57`, `0x54`, `0x56`, `0x1B`, and `0x3D` lengths
    already in the wire page. Buttons the inventory left unverified stay
    off that transcript.
16. **CLI and session log.** Each action from issues 1–15 has a row in
    `src/cli_actions/inventory.rs`, a command, help, and an offline check.
    Upload and store require a confirmation flag. New names land in
    [session-log.md](../session-log.md).

H03, H04, H17, H24, and H25 stay out of this list until a trace names the
caller or the bytes.
