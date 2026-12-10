# PODxt Live channel switch audit

[Issue #386](https://github.com/guirossibrum/VariaxWorkbench/issues/386) covers
the Live sidebar and the time from a slot click to the selected tone display. Tone
channels 1A–32D map to 128 zero-based MIDI Program Change indices. Moving
between banks in the sidebar sends nothing until a tone channel is selected.
Amp and FX setup slots use separate workflows.

## Build 691 owner trace

The local Linux trace contains two retained-route switches on PODxt Live
firmware 3.01. The issue reports eleven similar switches. The supplied file
supports the 715 ms example and a second switch at 706 ms. The table gives
elapsed times from the first click, rounded to milliseconds.

| Elapsed | Phase | Purpose and observation |
| --- | --- | --- |
| 0 ms | Accept | The sidebar queues recall and the worker claims the existing ordered route. |
| First 200 ms | Drain | The identity routine listens for queued input in up-to-100 ms polls. Both polls were empty. |
| 217–274 ms | Pre-verify | Identity confirms PODxt Live 3.01 (reply in 16 ms). Global 17 checks the source channel and global 28 checks that its working buffer is clean. |
| 274 ms | Send | One Program Change selects the destination. The PODxt returned the matching Program Change about 8 ms later and a controller event about 48 ms later. |
| 274–674 ms | Settle | The fixed 400 ms receive window checks for competing messages and incomplete framing. Echoes are observed through the window. |
| 674–715 ms | Post-verify | Global 17 confirms the destination and global 28 confirms it is clean. The verified receiver and its saved-slot evidence remain usable. |
| 715 ms | Apply | Build 691 first showed the saved tone here. The switch requested no tone dump or library read. |

The second switch sent its Program Change at 265 ms, began its post-check at
665 ms and applied at 706 ms. These are host trace times. They establish
message and UI timing on the captured route. The time at which the audio
changed was unmeasured.

## Release 1.0 selection

[The P01 owner decision](https://github.com/guirossibrum/VariaxWorkbench/issues/386#issuecomment-7259032028)
applies to every Live channel click. Line 6 Edit 3.06 uses
`L6Editor.SetCurrentPatch` → `SendEditBufferOrPC` → `ChangeDeviceProgram`
to send one Program Change before Swing paints the selected local tone.

Workbench serializes accepted clicks FIFO. Under the [#583 owner decision](https://github.com/guirossibrum/VariaxWorkbench/issues/583), a click on the verified playing channel sends nothing when its displayed draft is already playing. An unverified channel or a retained draft that differs from the playing tone follows the existing selection path. Other clean selections send one Program Change. The worker uses the
verified attachment and rig lease and publishes the local saved copy after
the send. It sends no pre-switch globals, pack queries, or tone reads. A
missing local copy gets one addressed read after Program Change and enters
the local library for subsequent selection. Initial and manual Refresh
([#397](https://github.com/guirossibrum/VariaxWorkbench/issues/397)) and
save notifications ([#390](https://github.com/guirossibrum/VariaxWorkbench/issues/390))
keep the local library current.

A send failure leaves the previous tone visible and reports the failure.
The switch uses no automatic resend or confirmation prompt. Physical
channel changes continue through Follow. The switch leaves unsaved hardware
tweaks behind. App edits remain in their channel's local draft, with the
saved device image and Draft marker shown on selection when automatic draft
replay is unavailable. See the [generated switch state](../switch-state.md) for
current availability. Hardware replay verification is
tracked in [#268](https://github.com/guirossibrum/VariaxWorkbench/issues/268).

The proposal to retain unsaved hardware tweaks while keeping the fast
switch is tracked after release 1.0 in
[#409](https://github.com/guirossibrum/VariaxWorkbench/issues/409).

## CLI and checked procedures

- **CLI `device select podxt CHANNEL --yes --confirm`.** The command checks
  identity when establishing its route, sends one Program Change, then
  reports `sent` after checked release. The command sends no globals, pack
  queries, tone reads, or read-back. [CLI selection contract](../cli-coverage.md#recall).
- **CLI `device recall podxt`.** Consent is required before opening a route.
  Admission drains for 200 ms and listens for up to the full 3 s uniqueness
  window to reject multiple identity replies. The tool then runs the
  checked addressed recall transaction and its own identity check. Explicit
  discard consent permits a second checked transaction if the first returns
  an edit conflict. The CLI reports checked playing state after successful
  release. The independent Device Check channel procedure also uses identity
  and playing and stored-tone reads. With no known source address it scans the
  128 saved tones for a unique match. Each stored read uses a 3 s reply
  window and 100 ms settle. Its selection and optional return each pause
  400 ms and drain 50 ms before reading the edit buffer with a 2 s window.
  [CLI recall contract](../cli-coverage.md#recall),
  [CLI entry point](../../src/cli_device/workflow/recall.rs),
  [Device Check transaction](../../src/podxt_live.rs).
- **Rig Check 4.7.** The reversible check verifies the starting working
  buffer against the session snapshot and uses the same-run backup for source
  and target comparison. `recall_editor_channel` drains and identifies,
  reads the current channel and edit buffer, checks the addressed source,
  reads the addressed target and packs, and rechecks global 17. The target
  and return calls share the 400 ms pause, 50 ms listen, 200 ms echo drain,
  edit-buffer read and global 17 check. When a starting unsaved buffer must be
  preserved, the separate restore path verifies the library backup, reloads
  the saved start as necessary, and uses the checked whole-tone restore for
  the unsaved content. Reloading a saved start uses identity, 400 ms after
  Program Change, then a checked current-tone read. Step 7.3 first checks
  identity, current tone and global 17 in case the person is already on
  the requested slot. Otherwise it listens for the physical channel notice
  during the guided window. A matching notice must stay current for 100 ms
  before one edit-buffer read with a 2 s reply window. A competing notice
  invalidates the read. It compares the target and return with the same-run
  backup and quarantines outstanding replies from interrupted reads.
  [Rig Check parity](rig-check/workbench-code-parity-audit.md),
  [reversible check](../../src/rig_check/live.rs),
  [physical selection](../../src/rig_check/guided.rs).
- **Linked Variax recall.** The CLI verifies the PODxt and reads the guitar's
  baseline metadata on separate checked routes. The shared addressed recall
  validates the active tone and destination link against that baseline before
  Program Change. After verified PODxt selection and release, the CLI gives
  the guitar up to 10 s to settle and checks its metadata via the relay. The
  preapproved return after a failed linked result uses the same checks, settle
  and metadata comparison when cleanup and source evidence permit. The PODxt
  recalls the linked model itself. The older owner-run 5B → 1B → 5B probe is
  a separate bounded procedure. A PODxt MIDI echo cannot verify the guitar.
  [Linked CLI contract](../cli-coverage.md#recall),
  [linked workflow](../../src/cli_device/workflow/variax_recall/linked.rs),
  [owner probe evidence](../reference/podxt-variax-relay.md).

## Trace records

The switch operation records the labelled PODxt `send` phase and its
outcome. A matching Program Change and a subsequent live-state Controller
observation can add `program_echo` and `controller_echo` records on that same
operation. The existing receiver supplies these events in its normal idle
polling, with bounded attribution by target and receipt time. The app
completes the switch independently of those records. A matching echo does
not trigger a separate Follow read. A different physical selection still
goes through Follow. Logs carry no tone names, preset data or raw packets.
