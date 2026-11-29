# PODxt Live channel switch audit

[Issue #386](https://github.com/guirossibrum/VariaxWorkbench/issues/386) covers
the Live sidebar and the time from a slot click to verified recall. Tone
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

## Owner decision of 2026-11-29

Line 6 Edit 3.06 and Variax Workbench 1.75 use the same selection flow in
`L6PatchManager.SetCurrentPatch`. The clean branch selects a saved channel
with one Program Change, then changes the display. The unsynchronized
branch sends an edited copy to the working buffer. The owner's final
decision adopts the clean branch for proved Workbench copies.
[Static trace and scope](podxt-usability-review.md#cached-clean-recall-checkpoint).

| | Build 691 covered selection | Sound-first covered selection |
| --- | --- | --- |
| App sends | Identity, two globals, Program Change, two globals | One Program Change |
| App waits | 200 ms drain, reply windows, 400 ms settle | The link write itself |
| App displays | Cached copy after post-switch verification | Cached copy after successful send |

Workbench uses the fast branch only on the current verified attachment
with the same continuously observed receiver, proved source and destination
slots, a known playing buffer matching the saved source, and no local
draft at the destination. Save notices, coverage loss, replacement and
unsaved edits can require the existing checked route. The loaded tone
comes from the same covered saved copy, and the app records the send
outcome separately from a verified read-back.

A failed send leaves the previous tone visible and reports the failure.
There is no automatic resend. Each accepted click is serialized in order
through the editor's worker and the route's rig lease. The toolbar stays
in place. Physical channel changes continue through the existing incoming
Program Change and Follow path. The original edited-copy send remains
subject to the existing closed automatic draft-replay switch. The checked
draft and unsaved-edit protections remain active.

## Checked procedures and entry points

- **GUI, checked addressed fallback.** An invalid or unavailable cache before
  Program Change uses `recall_live_channel_checked`. It drains and identifies,
  reads global 17 and the current edit buffer, then reads the addressed saved
  source for comparison. A known exact outgoing draft can permit recall. An
  ambiguous or conflicting edit needs confirmation. When selection can proceed
  it reads the addressed target for expected bytes, reads installed packs to
  render the result, rereads the working buffer to detect edits during the
  addressed read, and rechecks global 17 to detect a physical switch. Same-slot
  selection reads the playing state with zero Program Changes. A confirmed
  continuation rebinds the playing tone to the consent before selecting.
  Ordinary addressed reads use up to 3 s for the dump and a 100 ms settle for
  the optional block-end message and competing replies. Current-buffer and
  pack reads use up to 2 s and global 17 up to 300 ms. After the single
  Program Change, the procedure pauses 400 ms, listens 50 ms, then drains
  write echoes for 200 ms before requesting the edit buffer and rechecking
  global 17. It compares the result to the addressed target and publishes only
  after checked release. This fallback sends its Program Change **after**
  the identity, source and destination reads and admission checks described
  above. If the result is uncertain, the editor keeps the previous snapshot
  and offers the existing **Read playing tone** when the route is usable.
  A pending reply or uncertain release can require reconnect.
  [Addressed read rationale (#300)](https://github.com/guirossibrum/VariaxWorkbench/issues/300),
  [editor transaction](../crates/line6-devices/src/family/podxt/live_edit.rs).
- **CLI `device recall podxt`.** Consent is required before opening a route.
  Admission drains for 200 ms and listens for up to the full 3 s uniqueness
  window to reject multiple identity replies. The CLI then runs the same
  checked addressed editor transaction and its own identity check. Explicit
  discard consent permits a second checked transaction if the first returns
  an edit conflict. The CLI reports checked playing state after successful
  release. The independent Device Check channel procedure also uses identity
  and playing and stored-tone reads. With no known source address it scans the
  128 saved tones for a unique match. Each stored read uses a 3 s reply
  window and 100 ms settle. Its selection and optional return each pause
  400 ms and drain 50 ms before reading the edit buffer with a 2 s window.
  [CLI recall contract](cli-coverage.md#recall),
  [CLI entry point](../src/cli_device/workflow/recall.rs),
  [Device Check transaction](../src/podxt_live.rs).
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
  [reversible check](../src/rig_check/live.rs),
  [physical selection](../src/rig_check/guided.rs).
- **Linked Variax recall.** The CLI verifies the PODxt and reads the guitar's
  baseline metadata on separate checked routes. The shared addressed recall
  validates the active tone and destination link against that baseline before
  Program Change. After verified PODxt selection and release, the CLI gives
  the guitar up to 10 s to settle and checks its metadata via the relay. The
  preapproved return after a failed linked result uses the same checks, settle
  and metadata comparison when cleanup and source evidence permit. The PODxt
  recalls the linked model itself. The older owner-run 5B → 1B → 5B probe is
  a separate bounded procedure. A PODxt MIDI echo cannot verify the guitar.
  [Linked CLI contract](cli-coverage.md#recall),
  [linked workflow](../src/cli_device/workflow/variax_recall/linked.rs),
  [owner probe evidence](podxt-variax-relay.md).

## Trace records

The switch operation records the labelled PODxt `send` phase and its
outcome. A matching Program Change and a subsequent live-state Controller
observation can add `program_echo` and `controller_echo` records on that same
operation. The existing receiver supplies these events in its normal idle
polling, with bounded attribution by target and receipt time. The app
completes the switch independently of those records. A matching echo does
not trigger a separate Follow read. A different physical selection still
goes through Follow. Logs carry no tone names, preset data or raw packets.

## Owner proposal for the checked fallback

Moving Program Change ahead of the checked fallback's reads would change
what those reads can establish. The outgoing working buffer must be
protected before Program Change, and the destination copy may be missing,
stale, or from an older attachment. The current fallback therefore reads
and checks the source and target before sending. The fastest candidate is
to establish any required outgoing protection earlier during normal
operation, retain evidence for the same attachment, send one Program
Change when the user clicks, then fetch the destination only if the
display needs fresh bytes. If outgoing proof is missing or dirty, obtain
it or obtain the user's consent first. Any revision of the checked wire
order requires a separate owner decision.
