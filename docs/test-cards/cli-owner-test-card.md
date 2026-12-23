# CLI test card for Linux and macOS

This card covers [#378](https://github.com/guirossibrum/VariaxWorkbench/issues/378),
from the [CLI parity work](../cli-coverage.md). Use one PODxt Live 3.01 with the Variax
600 3.10 connected over VDI. Close Workbench and other device
clients. Start with known saved settings and no unsaved PODxt edits. Note the
starting guitar bank and slot, PODxt channel, displayed tone and linked
guitar model. Keep verified library backups and the restore procedure
available before the reversible checks. Run one command at a time and
check its result before proceeding.

Set `WB` to the absolute path of the **variax-workbench** CLI from the same
revision, build number and USB profile as the test package. The current
[release workers](../release-build.md) include the CLI alongside
Workbench. On Linux, use the sibling `variax-workbench`. On
macOS, use `Variax Workbench.app/Contents/MacOS/variax-workbench`. Both
build the CLI with `--bin variax-workbench --no-default-features` and the
test package's pinned toolchain, revision, build number, target and TRACE
log profile. Linux and macOS use `--features gui,pinned-math,usb`
(`pinned-glibc-corpus-v1`).

Run from a fresh private folder. Create an empty `captures` subfolder, put a
copy of a fixed 12-bank library at `draft.vwb` and a known model copy at
`draft.vwm`. On Linux choose a preserved full Variax backup for
`VARIAX_BACKUP`. Choose a preserved complete PODxt backup for
`PODXT_BACKUP` or set it to the path returned by the PODxt capture in step 4
before doing its backup verification. In shell examples the quoted variables
expand to directory paths. In the interactive sessions, replace the literal
`PODXT_BACKUP` with that actual path, keeping the quotes. Use new destination
names when repeating a report or file copy.

## 1. Offline sanity

Keep the rig USB disconnected for this section. Use the CLI's own offline
outputs to check the installed build.

```sh
"$WB" --version
"$WB" math-profile
"$WB" diagnostics status
"$WB" coverage
"$WB" device capabilities
```

- Expect `Variax Workbench VERSION (build NUMBER)`, the diagnostics status
  with `Build default level: TRACE` and the local log folder, and a Markdown
  coverage inventory with command or issue mappings. Compare the version,
  build and math profile against the delivery manifest. Capabilities prints catalogue models,
  firmware and declared operations. These commands produce text and have no
  JSON fields. Firmware archive inspection is also offline. If testing it,
  provide a local PODxt Live archive as `podxt-firmware.bin` in this folder and expect
  a text container summary or an input-format error.

```sh
"$WB" device firmware podxt podxt-firmware.bin
```

- The offline commands above have no device-session records. Stop if the
  executable, build number, log level or required CLI coverage differs.
  From the source checkout, run
  `python3 packaging/cli_owner_card_check.py "$WB"` for a help-only check.
  It runs five fixed help entry points and never runs the command lines in
  this card.

### Evidence and stop rules for steps 2–6

For [#320 session evidence](../session-log.md), capture stdout and stderr
privately and copy the relevant JSONL files as you go. Workbench retains
the current and previous session groups. Use these offline commands to locate
and inspect a closed session file selected by timestamp. Set `LOG` to its full path.

```sh
"$WB" diagnostics logs
"$WB" diagnostics status --log "$LOG"
```

Expect a list of paths and a text status for the chosen file. In JSONL match
the version, build and revision to the delivery and correlate the operation
and child records within that session. Check the typed action, disposition,
request/reply or outcome, and `checked_release` with `success: true` for
each acquired native route. Successful action records can be below the
public build's ERROR threshold. Preserve and report any `queue_overflow`
or `size_limit` when recording evidence. Keep console reports containing
names, IDs or values private too.

Ordinary device JSON reports have `units` and optionally `error`. Every
unit has `id`, `family`, `model`, `firmware`, `route`, `state` and
`operations`, with optional operation-specific fields below. A refused
report before discovery has `units: []` and an `error`, and the command
exits nonzero. Stream JSON is one object per line and the guided and
interactive modes use text.

For active operations press **Ctrl+C once** to request stop. Wait for the
command's output and checked release before touching the USB connection or
starting the next operation. Stop the card on a mismatch, unverified
identity, unexpected traffic, or failed release. Preserve the output and
log before retrying. If a working-buffer write or preset selection might
have reached the device, inspect the playing state before deciding whether
to restore it. Keep partial backup folders separate from verified backups.

## 2. Passive device list

Connect the supported rig and leave the controls alone.

```sh
"$WB" device list --json
```

Expect one PODxt Live unit in `observed` state and its possible guitar
route in `bridge_candidate` state. Before verification, `firmware` is
null and the guitar has no verified operations. The PODxt and guitar have
distinct IDs. Commands below assume a single eligible rig. If selection is
ambiguous, use the relevant family ID from this output for commands that
support `--unit ID`. For the PODxt session place it before any script
argument. Native admission can still refuse a multiply attached rig.

Both displays and playing settings stay put. Check the discovery or
inventory records for an OS observation with no native open, request or
release. Stop if the expected routes are absent.

## 3. Decline each active operation

Run the lines individually. The nonzero results below are expected. The
complete argument shapes keep the test focused on consent. Input paths
used only on refusal can be placeholders.

```sh
"$WB" device status --json
"$WB" device status podxt --json
"$WB" device status variax --json
"$WB" device read-current podxt --json
"$WB" device read-current variax --json
"$WB" device backup podxt --output captures --json
"$WB" device backup variax --output captures --json
"$WB" device backup variax --full --output captures --json
"$WB" device download variax --library --output guitar.vwb --json
"$WB" device download variax --edit-buffer --output current.vwm --json
"$WB" device download variax --retry-guitar --json
"$WB" device download variax --recover-driver --json
"$WB" device download podxt --tone-bank --output channels.l6c --json
"$WB" device download podxt --library --output library.l6b --json
"$WB" device download podxt --startup-tone --output current.l6t --json
"$WB" device download variax --skip --json
"$WB" device check --report < /dev/null
"$WB" device follow variax --json
"$WB" device follow podxt --json
"$WB" device tuner podxt --json
"$WB" device review-locker-channel podxt 1B --confirm --json
"$WB" device review-current-store podxt --confirm --json
"$WB" device verify-current-store-backup podxt "$PODXT_BACKUP" --confirm --json
"$WB" device verify-whole-tone-backup podxt "$PODXT_BACKUP" --confirm --json
"$WB" device stage podxt drive 64 --confirm --json
"$WB" device edit podxt drive 64 --confirm --json
"$WB" device try-current-tone --confirm
"$WB" device recall podxt 1B --confirm --json
"$WB" device recall variax T-Model 1 --confirm --json
"$WB" device recall variax-linked 1B --confirm --json
"$WB" device read-unmodified variax draft.vwb read.vwb --slot 2 0 --confirm --json
"$WB" device revert variax draft.vwb revert.vwb --slot 2 0 --confirm --json
"$WB" device write-to-device variax draft.vwb "$VARIAX_BACKUP" --slot 2 0 --confirm --json
"$WB" device sync variax draft.vwb "$VARIAX_BACKUP" --slot 2 0 --confirm --json
"$WB" device store podxt 1B "$PODXT_BACKUP" --confirm --json
"$WB" device store-current podxt 1B "$PODXT_BACKUP" --confirm --json
```

Set a nonempty placeholder directory name for either backup variable when
the backup is still pending. Expect a consent error, except that Variax
Write and Sync report the closed store switch first. Follow and tuner
write the consent error to stderr without emitting a stream sample.
Device Check defaults to No on EOF or Enter, stops at step 1, and prints
a text report of that declined check, and exits nonzero. It uses per-step
prompts instead of a `--yes` flag. Download emits one JSON line with
`state: refused`, `read: 0`, `total: 0` and the consent detail. Explicit
skip finishes successfully with `skipped` and zero counts. Check Allow
Download blocked and Skip Download decisions.

Start a PODxt session and enter the following lines interactively. It starts
in Edit. Test a consent decline for Live Tap in step 5, where the session
is already in Live mode after an authorized read.

```sh
"$WB" device edit-session podxt
```

```podxt-session
stage drive 64
apply --confirm
undo --confirm
enter-live
recover
control drive 64 --confirm
resend-whole-tone "PODXT_BACKUP" --confirm
replay-draft "PODXT_BACKUP" --confirm
discard staged --confirm
quit
```

Expect local staging and discard to succeed. The send or read lines
report their consent requirement on stderr with a line number. A session
containing refused lines exits nonzero. Start a separate file editor session
with the local Variax model.

```sh
"$WB" session
```

```editor-session
open variax draft.vwm
device download variax --json
variax live-edit --confirm
variax send-edit-buffer --confirm
podxt device-locker read 1B --confirm
podxt device-locker store 1B --confirm
quit
```

Expect the model to open and both sends to report that they require
`--yes` and `--confirm`. The Tone Locker read and store also refuse with
`Name the device slots and supply both --yes and --confirm.` The Locker
read rejects missing consent before recording native read intent. The
editor-session download has the same refusal JSON as the standalone
command. The other interactive messages are text. For all declines,
the playing selections and settings stay unchanged. Check for typed
consent No, blocked or cancelled actions where emitted, and absence of
an open, send, read, or checked release for the refused operation. The
local file-open and staged edits are expected log activity. Stop if a
decline reaches discovery or device traffic.

## 4. Identity, reads, Follow and library capture

### Identity and current settings

```sh
"$WB" device status --yes --json
"$WB" device status podxt --yes --json
"$WB" device status variax --yes --json
"$WB" device read-current podxt --yes --json
"$WB" device read-current variax --yes --json
"$WB" device check --report --save-report device-check.txt
```

- Status verifies both units or the named family and reports `state:
  verified`, firmware and admitted read operations. Variax uses the
  verified PODxt bridge. Verify the two recognized models and firmware.
- PODxt current reports `tone.name`, `tone.summary` and
  `tone.controller_values` (128 raw controller values). Variax current
  reports `settings.scope: current_settings_metadata`, `settings.name`
  and `settings.parameters` from the two current settings blocks. Match
  both names and visible settings to the rig. Keep the PODxt baseline JSON
  for restoration checks. The Variax result describes current settings.
- In Device Check answer `yes` at each offered prompt, in order. Expect
  USB recognition, bounded identity, and current Variax settings and PODxt
  tone. A later step is offered only after the prior one passes. Step 4
  stays unavailable. Verify the stage results on stderr and the sanitized
  steps 1–2 report both on stdout and in the new file. This is text only.
  Press Enter to decline a prompt or Ctrl+C to stop during a step.
- The rig stays on the same models, channel and settings. Check Device
  Check consent, verification/stage outcomes, identity and current-read
  exchanges, and checked release for each opened route. An open refusal
  has no request or acquired route to release.

### Follow and tuner

```sh
"$WB" device follow variax --yes --json
"$WB" device follow podxt --yes --json
"$WB" device tuner podxt --yes --json
"$WB" device tuner podxt --yes --analog
```

Run each separately. During Variax Follow gently move and restore the volume
knob. Expect `unit`, `event: volume` and `value`. Manual selection can also
produce `preset` with `bank` and one-based `slot`. For PODxt Follow, select
a known saved channel with a known guitar link and return to the starting
channel using the footswitches. Expect
`channel` with `label` and a `current_tone` refresh with `name`. Controller
updates, if present, have `number` and `value`. The stream does not send
editor changes. Verify the PODxt and guitar have returned to their
baselines before moving on.

For the tuner, pluck one string and verify the PODxt enters tuner mode. Its
samples have `event: tuner`, `note`, signed `cents` and `pitch_status`.
The analog command displays a text meter. It ends automatically within
the 60-second sampling bound or on Ctrl+C. Verify normal playing mode
returns. Both streams provide an `ended` event with `outcome` after
checked release, or an `error` event with `state` and `detail` when
the stream fails after selection. Check typed Follow or tuner
start/stop, observed events, tuner enable/disable and checked release.
Use Ctrl+C to finish each Follow before starting the next command.

### Device Check library backups and Variax reload

```sh
"$WB" device backup podxt --output captures --yes --json
"$WB" device backup variax --output captures --yes --json
"$WB" device backup variax --full --output captures --yes --json
"$WB" device read-unmodified variax draft.vwb read.vwb --slot 2 0 --yes --confirm --json
"$WB" device revert variax draft.vwb revert.vwb --slot 2 0 --slot 2 1 --yes --confirm --json
```

- Run PODxt backup on both platforms. Expect `backup.path` (new dated
  directory), `backup.complete: true`, `backup.captured_entries: 299`
  and a SHA-256 manifest. The PODxt stays on its current tone. Check
  backup consent, worker start/completion, current-before/current-after
  and addressed stored reads, and checked release.
- Run Variax backups on Linux. Both capture 60 slots and 12 bank names.
  For full capture, verify the manifest's complete 3,276-byte program
  files. The selector changes during both sweeps. Check the returned
  `detail` for switch-back and compare the physical selection to the
  recorded baseline. Check backup worker records, sweep and any retry
  phases, preset return and checked release. On macOS the two backup
  commands refuse with `Device Check does not offer that backup on this
  platform.` before opening a route.
- Run Read unmodified and Revert on Linux. The CLI uses zero-based
  positions and writes a new fixed library copy while preserving
  `draft.vwb`. Expect `variax_sync.verified` of `[[2,0]]` and
  `[[2,0],[2,1]]` respectively, empty `pending`, `store_unknown:
  false` and the new `output` path. These reads select the requested
  presets and leave the last position read playing. Restore the original
  guitar preset manually after checking the result. Check `read_unmodified`
  or `revert_slot` action, confirmation, reads and release. On macOS both
  report `Variax library device actions are unavailable in this build.`.
- For a controlled cancellation of a sweep, press Ctrl+C once between
  slots. Wait for the partial result and checked cleanup, including any
  Variax switch-back attempt. A started partial capture can leave an
  `-INCOMPLETE` folder and exits nonzero. Confirm its count and
  `backup.complete: false` when a partial report is published. Stop if
  the return or checked release fails.

### Connected-editor downloads and recovery

These [#368](https://github.com/guirossibrum/VariaxWorkbench/issues/368)
commands produce editor documents, separate from the Device Check
capture folders. Run each separately.

```sh
"$WB" device download variax --library --retry --yes --output guitar.vwb --json
"$WB" device download variax --edit-buffer --yes --output current.vwm --json
"$WB" device download variax --retry-guitar --yes --json
"$WB" device download podxt --tone-bank --yes --output channels.l6c --json
"$WB" device download podxt --library --yes --output library.l6b --json
"$WB" device download podxt --startup-tone --yes --output current.l6t --json
```

- JSON lines have `state`, `read`, `total` and optional `detail`. Expect
  a terminal `complete` with counts of 60 for the Variax library, 1 for
  Edit Buffer and Retry Guitar, then 128, 299 and 1 for the PODxt reads.
  Document reads publish the named new file after checked completion.
  Retry Guitar verifies the connection and publishes no file.
- During the Variax library sweep watch the model selection advance and
  verify the original selection returns. `--retry` only repeats silent
  or incomplete preflight after checked release. If a retry occurs,
  check its reason and delay in the log. Do not induce failure to force a
  retry.
- Edit Buffer is available on supported Linux and macOS USB routes.
  On macOS use the verified PODxt Live relay described below. An opened
  route without working-buffer read support refuses the capture before
  issuing the two settings reads.
- PODxt reads leave the current channel and tone unchanged. The tone
  bank contains saved channels, the full library contains tones and
  setups, and the startup capture represents the playing tone. Check the
  corresponding PODxt typed refresh/read action, addressed or current
  reads and checked release.
- Check Allow Download, the family action (Download, Get Edit Buffer,
  Retry Guitar, Refresh Tone Bank, Read Library or Read Startup Tone),
  verification, sweep and checked release. After Ctrl+C wait for any
  Variax preset return and route cleanup. A stopped, partial or detached
  read exits nonzero and does not publish a document. Check terminal
  `state` and `detail`. If the PODxt result says a reply may remain,
  follow its reconnect instruction before retrying.

Use the Linux recovery command only when the guitar interface is already
observed unbound and you choose to recover it. Leave this step
skipped on a healthy rig. Do not detach a working driver to set up the test.

```sh
"$WB" device download variax --recover-driver --yes --json
```

Expect one verified result (`state: complete`, `read: 1`, `total: 1`)
on successful recovery and identity. No document is written. The
driver binding may change and the playing model should stay put.
Check Confirm Guitar Recovery, identity and checked release. On macOS
the Linux-required refusal is expected before discovery. If recovery
fails, preserve its detail and stop rather than cycling the driver.

To verify session handoff without writing the connected capture
immediately, open a fresh editor session.

```sh
"$WB" session
```

```editor-session
device download podxt --startup-tone --yes --json
open-downloaded podxt
save-as retained-tone.l6t
quit
```

Expect the same one-entry progress and `Retained capture` message,
then a new tab and the named saved copy. The playing tone stays unchanged.
Check the startup read and release followed by the local editor actions.
If the read stops or fails, stop the test before opening a capture.
Session progress can contain JSON lines alongside text messages.

#### Paired macOS Variax Get check (#435)

Use the same macOS USB package and verified PODxt Live relay throughout.
Keep the Variax attached with a known saved preset selected and no unsaved
working-buffer edits. Record the build, revision, route, guitar bank and
slot, and starting model. Follow the card's private output and backup
instructions.

1. With Workbench and other device clients closed, run the
   `--edit-buffer` command above with a fresh private `current.vwm` path.
   Record the terminal result and checked release, and confirm the guitar
   still has the starting preset selected.
2. Open Workbench from the same package. Let startup finish, then confirm
   the starting preset and working settings before using
   **Guitar actions → Read current model from guitar…**. Save the captured
   model to a fresh private `gui-current.vwm` with **Save As…**. Confirm
   the preset remains selected and record the held connection's checked
   release when Workbench closes.
3. Compare decoded names, body and pickup choices, controls, and tuning in
   the two models. Correlate each explicit read with its two 32-word
   metadata requests at 851 and 883 and check that neither read sends a
   Program Change. Record any intervening startup activity and any GUI
   audition after adoption separately. If startup leaves a different
   preset or working model, record the comparison as incomplete.

Keep the model files and raw session logs private. Record the results against
the [native acceptance criteria](https://github.com/guirossibrum/VariaxWorkbench/issues/435).
The [merged offline and macOS compile checks](https://github.com/guirossibrum/VariaxWorkbench/issues/435#issuecomment-7269149866)
verified the shared two-span procedure.

### PODxt read-only preparation

Set `PODXT_BACKUP` to the complete verified capture. Review a known saved
channel (use `1B` only when you know the destination and its linked setting).

```sh
"$WB" device stage podxt drive 64 --yes --confirm --json
"$WB" device review-locker-channel podxt 1B --yes --confirm --json
"$WB" device review-current-store podxt --yes --confirm --json
"$WB" device verify-current-store-backup podxt "$PODXT_BACKUP" --yes --confirm --json
"$WB" device verify-whole-tone-backup podxt "$PODXT_BACKUP" --yes --confirm --json
```

- Stage previews a control and returns `state: staged` with `edit.control`,
  `channel`, `before`, `requested`, `observed: null` and `unsaved`.
  Check preview intent and validation, read traffic and release.
- The four review/verification operations return `state: verified` with
  `detail`. Expect the Locker's addressed tone and any linked-guitar warning,
  the playing channel and tone (with the store approval reason), then backup
  verification details naming the playing slot and relevant tones. Check
  the matching typed PODxt review/verify action and result, addressed or
  current reads, and checked release. Backup checks authorize no later send.
- All five leave the devices as they were. Use Ctrl+C and wait for release
  on a stop. A missing backup or a changed rig ends the test before edits.

### PODxt Tone Locker addressed reads

Start a file editor session. Read one known saved tone and one known amp
setup. Use the matching family ID with `--unit ID` if needed.

```sh
"$WB" session
```

```editor-session
podxt device-locker read 1B amp:1 --yes --confirm
podxt device-locker status
podxt device-locker open 1B
quit
```

Expect `Read 2 device slots.`, a list including both slots, and a separate
editor tab containing the saved tone copy. This is text with no JSON
fields. The PODxt and guitar stay on their original sounds. In the log
check the PODxt Read Library action, addressed slot reads, checked
release and the local Open Device Copy action. On Ctrl+C wait for the
read and cleanup to finish. Preserve any stopped-session error and end
that session before another attempt.

## 5. Released and reversible PODxt operations

The source opens the PODxt G6 editor, temporary Device Check Try and
saved-channel selection paths in
[`hardware_gates.rs`](../../src/hardware_gates.rs). Use both platforms'
supported native USB routes. Keep the fresh PODxt read from step 4. Choose
a Drive target of 64 unless that is already the baseline, in which case
use 65. The example uses 64. Set `DRIVE_BEFORE` from the `before`
reported by the stage preview. Keep the rig's volume at a safe level.

```sh
"$WB" device edit podxt drive 64 --yes --confirm --json
"$WB" device edit podxt drive "$DRIVE_BEFORE" --yes --confirm --json
"$WB" device read-current podxt --yes --json
"$WB" device try-current-tone --yes --confirm
```

Expect `state: verified` and `edit` with the channel, control, before,
requested and matching observed values and the `unsaved` state. The
first edit changes Drive on the same channel. The second restores it.
Compare the full reported controls and tone name with your baseline.
Try gives a text summary of the temporary edit and verified restoration
of the tested controls. Check that the PODxt ends on the original channel
and settings. Logs show the PODxt edit request, confirmed target and
verified read-back or Try consent, worker, edit and restore observations,
and checked release. If stopped during Try, wait for the in-flight shared
restore and release. After an interrupted direct edit, read current and
compare before deciding how to restore.

Start a fresh PODxt session. Type each line only after checking the
previous result. Choose different Drive/Bass values if the examples
already match your baseline.

```sh
"$WB" device edit-session podxt
```

```podxt-session
enter-edit
stage drive 64 bass 55
tap-tempo 500
pending
apply --yes --confirm
undo --yes --confirm
pending
enter-live --yes
tap-tempo 600
control drive 64 --yes --confirm
tap-tempo 600 --yes --confirm
undo --yes --confirm
recover --yes
end-edit-session --confirm
pending
quit
```

- In Edit, stage and Tap only queue changes. Apply shows requested and
  observed values and the unsaved playing draft. Undo reports the original
  playing snapshot verified byte for byte. Check that stage leaves the
  display and sound unchanged, and Apply and Undo affect the same
  channel and restore the baseline. If Apply is partial, the CLI may try
  controller-based Undo. Require verified read-back before continuing.
- Enter Live reads the playing tone and prints the mode change. The first
  Live Tap above is deliberately missing consent and must refuse with no
  send. Control and confirmed Live Tap show verified live read-back.
  Undo restores the original playing snapshot. Recover reads the current
  buffer and reports recovery. End clears the snapshot
  and staged controls. Check `pending` before quitting. An intentional
  refused line can make the session exit nonzero. These are text outcomes.
- Check typed PODxt queued/read-back controls, Apply/Undo, Enter Live,
  Tap, Recover, End and checked release. Local staging and the declined
  Live Tap must have no device writes. On failure or stop, wait for cleanup
  and inspect the playing tone. Undo can refuse on a changed attachment,
  channel, packs or externally edited tone. Keep the session open until
  the playing state and pending local work are accounted for.

### Saved PODxt channel and return

Set `START_CHANNEL` to the original clean saved channel. Confirm **1B** is
a known different saved channel with a known linked-guitar setting, or
replace it with a known alternate. Use the read-only Locker review above
to check the link warning first. Keep `--discard-playing-edits` off this
card's live recall, so any unsaved playing tone blocks the switch.

```sh
"$WB" device recall podxt 1B --yes --confirm --json
"$WB" device recall podxt "$START_CHANNEL" --yes --confirm --json
"$WB" device read-current variax --yes --json
```

The accepted recalls report `state: verified`, `recall.channel`,
`recall.tone` and `recall.linked_variax`. Verify the PODxt display, tone
and return. The linked field comes from the PODxt tone, so check the guitar
separately and manually return its starting model if needed. Check typed
PODxt synchronization requested/confirmed, saved-slot evidence,
Program Change and playing read-back, followed by checked release.
On an interrupted switch, inspect the playing channel and guitar before
trying to return. Do not confirm discard to clear an unexpected draft.

## 6. Confirm closed-switch refusal in builds with those switches closed

Use this section only with a build that closes the relevant switches.
Disconnect the rig USB after completing checked release in step 5. The
refusals below occur before discovery, so you can verify the messages
with the rig disconnected. Keep the controls and backups as they were.
Use the complete command shapes with both flags. An error about the rig
being absent instead of the stated switch reason is a build mismatch.

```sh
"$WB" device store podxt 1B "$PODXT_BACKUP" --yes --confirm --json
"$WB" device store-current podxt 1B "$PODXT_BACKUP" --yes --confirm --json
"$WB" device write-to-device variax draft.vwb "$VARIAX_BACKUP" --slot 2 0 --yes --confirm --json
"$WB" device sync variax draft.vwb "$VARIAX_BACKUP" --slot 2 0 --slot 2 1 --yes --confirm --json
"$WB" device recall variax T-Model 1 --yes --confirm --json
"$WB" device recall variax-linked 1B --yes --confirm --json
```

| Command | Switch evidence | Expected `error` |
| --- | --- | --- |
| PODxt `store`, `store-current` | `STORE_OWNER_APPROVED` and `PODXT_REPLACEMENT_STORE_OWNER_APPROVED` are true. | With the corresponding approval disabled: This PODxt store path is disabled in this build. Backup verification is available offline. |
| Variax Write and Sync | `WRITE_TO_DEVICE_LOCKED` and `SYNC_TO_DEVICE_LOCKED` are false. [Variax shared admission](../../src/families/variax/device_sync.rs) | With the corresponding path locked: This Variax store path is disabled in this build. |
| Variax stored recall | Checked recall requires native slot evidence and a separate diagnostic sequence. `VARIAX_CHECKED_RECALL_LOCKED` is true. | Checked Variax recall reports that its switch is closed. |
| Linked recall | The separate linked Variax diagnostic sequence is disabled. | Linked Variax recall reports that its switch is closed. |

Expect `units: []` and nonzero exit. Check typed blocked store, Sync or
recall decisions (and the failed completion where emitted) and no
discovery, native open, send or release.

```sh
"$WB" session
```

```editor-session
open variax draft.vwm
variax live-edit --yes --confirm
variax send-edit-buffer --yes --confirm
quit
```

Expect a closed-switch error for each action when its switch is closed. The
manual send uses `MANUAL_EDIT_BUFFER_SEND_LOCKED`.
Check the blocked typed Variax editor commands and absence of any
device request. These are text errors. [Variax Live switches](../../src/families/variax/live_buffer.rs)

```sh
"$WB" device edit-session podxt
```

```podxt-session
resend-whole-tone "PODXT_BACKUP" --yes --confirm
replay-draft "PODXT_BACKUP" --yes --confirm
quit
```

With the whole-tone switch closed, both report a refusal before discovery.
Draft replay also has a separate `AUTOMATIC_DRAFT_REPLAY_APPROVED` switch and would
require Live mode after admission. Check blocked Resend/Replay and no
read, send, or release. These are text errors. [PODxt whole-tone admission](../../src/families/podxt/live_actions.rs)

### PODxt Tone Locker per-slot Sync refusal

In a fresh file editor session, load the verified backup as a local
baseline. Use two known saved tone slots. Choose staged names that differ
from the originals. Replace each `PODXT_BACKUP` inside the session with the
actual path.

```sh
"$WB" session
```

```editor-session
podxt device-locker load-backup "PODXT_BACKUP"
podxt device-locker rename 1A "CLI test A"
podxt device-locker rename 1B "CLI test B"
podxt device-locker queue sync
podxt device-locker backup "PODXT_BACKUP"
podxt device-locker prepare 1A
podxt device-locker store 1A --yes --confirm
podxt device-locker status
podxt device-locker cancel
podxt device-locker revert staged --confirm
quit
```

Expect a text preparation summary for 1A followed by
`PODxt store is not approved. Backup verification is available offline.`
Status should still show 1A next. Use Cancel to clear the queue and
Revert to discard both staged changes. Expect zero staged slots before
quitting. Verify the queue, backup preparation, blocked Store Sync Slot,
cancellation and revert records. No operation in this test opens the
rig. Both PODxt store approval switches are false. The refused line
makes the session exit nonzero.

### Other device entry points
The retired top-level `read-current` prints the replacement commands when
called with `--help`. Use the scoped `device read-current variax` test in
this card.

Record the platform, build and revision, result of each step, any skipped
route, final selections and checked release. Preserve the private console
output, JSONL and capture manifests.

## Guided parked-issue checks (#713)

The owner USB package includes `owner-checks.sh` and its matching switch
inventory. The guide covers the Variax 600 linked to one PODxt Live, plus
shared desktop, file, session-log and first-backup checks.
The report cites the [#697 coverage table](https://github.com/guirossibrum/VariaxWorkbench/issues/697#issuecomment-7997383357).

On Linux, run the script beside the package CLI. On macOS, the script is in
`Variax Workbench.app/Contents/Resources/`. Pass a fresh writable destination
outside the app or mounted disk image.

```sh
bash ./owner-checks.sh --dry-run
bash ./owner-checks.sh --run "$HOME/Documents/variax-owner-results"
```

Dry-run prints the plan without launching Workbench or writing files. In a
guided run, each CLI read starts only after a `yes`. Close the editor before
those reads so it releases the link. The full backup read steps through saved
sounds on Linux. The script leaves any working-buffer edits and persistent
writes to the owner in the editor. Each such prompt defaults to Skip and
requires the issue's starting state, approvals and restoration procedure.
Use the editor's per-action confirmations. If a switch is closed or missing,
the script marks the check skipped and identifies the switch.

A CLI observation records command completion. Answer `yes` to an owner
observation only when you verified every named behavior. Use `no` for a
mismatch and `skip` when evidence or prerequisites are missing. A grouped
result covers the behavior named in that row and may leave other issue
criteria open. The report is `report.txt` in the new directory. Review it,
add mismatch details, and keep captured presets and backup files local.

The PODxt Live reads capture current settings or save the library to a new
file. Editor Follow, hardware save notifications, first-backup progress and
log usefulness are owner observations in the same report. The Linux Hyprland
and USB permission checks are platform-specific. Skip any check whose
approved starting state, platform or required evidence is unavailable.
