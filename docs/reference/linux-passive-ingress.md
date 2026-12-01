# Shared Linux passive ingress for PODxt Live and Variax Follow

Static review of `405022afbf2f62d9090b59026a5facb79b35c12f` for the
[#275 follow-up](https://github.com/guirossibrum/VariaxWorkbench/issues/275#issuecomment-7231444392).
At that revision, the app used separate listeners and its ALSA input
lacked checked ownership and close. The exact read-only ALSA descriptor and
borrowed Variax USB interface still need joint native acceptance evidence.

## Linux Workbench shared receiver

The verified Linux PODxt listener owns an exact parent attachment and one rig
lease. Its ALSA input keeps running while a scoped child serves interface 1.
The child serializes VDI identity, the checked guitar sweep and preset Follow.
A received VDI transition revokes stale guitar tasks before the detection
thread consumes the ordered notice. Periodic identity can discover a guitar
when the Connected notice is absent. Healthy VDI activity leaves the PODxt
save window in place.

The combined editor fixture starts with only the PODxt, downloads its tone
bank once and exercises both first-guitar arrival routes. The Variax fake
drives the checked sweep and verified return, then feeds a selector event
through the real Follow parser. The selected preset changes with zero
outgoing bytes on either interface during the selector interval. With Follow
active, the normal PODxt sidebar performs 2A → 2B → 2A. The wire script
requires one Program Change and bounded confirmation per switch and permits
zero tone or bank dumps. A true foreground yield waits for both interfaces.
The fixture also covers an ALSA overrun followed by checked recall, and
separate tests cover rejection of stale guitar work and failures in either
checked finalizer.

The production path is Linux-specific. Native paired operation remains open
for hardware verification, including actual VDI delivery, firmware response
ordering, checked release and driver return. macOS adapter and owner
acceptance are tracked separately under #322. The Windows device route is
tracked under #262.

## Paired Workbench review at `08441e0f`

The Linux PODxt receiver now uses a descriptor-verified read/write ALSA link.
It keeps that link, the MIDI assembler and the same save window through the
PODxt bank download and eligible sidebar selections. A healthy bounded VDI
identity check can borrow the existing rig lease in an idle callback. The
reviewed tests cover paired startup with the guitar sweep first, successive
healthy idle probes and known PODxt reconnect address choices. Two other
states remain open under #275.

| Product case | Current ownership boundary |
| --- | --- |
| Preset Follow while PODxt retains its bank | Variax Follow calls `FollowDeviceLock::acquire_passive` before opening interface 1. It can remain Busy while the PODxt worker owns the only rig lease. Switching the lock back to a preempting acquisition would end the PODxt observation window. |
| First VDI plug after POD-only startup | A decoded VDI presence batch ends the PODxt receiver before detection publishes the notice. The late Variax sweep in turn acquires a foreground rig lease. Either can close the ALSA descriptor and expire bank proof. A missed Connected notice can reach the same sweep through the bounded identity watcher. |
| Reuse the synchronous idle callback | The callback occupies the PODxt receive loop until it returns. It can handle the bounded identity check. The library sweep performs a multi-request exchange and checks preset restoration. Preset Follow listens until stopped. Running either inline would stop the continuous ALSA pump and delay PODxt work. |

[Ordered receiver](../../src/app/detection/ordered.rs) ·
[Linux VDI watcher](../../src/app/detection/identity.rs) ·
[Variax Follow worker](../../src/families/variax/editor/follow.rs) ·
[Variax sweep worker](../../src/families/variax/editor/refresh.rs)

### Shared owner required for the next production slice

- Keep one rig lease on the verified parent generation. Keep interface 0
  open and pump its single ordered ALSA reader throughout interface 1 work.
  Run interface 1 work on a separate scoped execution path under a borrow
  of that lease, or use a pump that services both sources with bounded
  waits. A second acquisition of the same rig lock cannot provide this
  ownership. The existing bounded #275 probe is a precedent for separate
  input framing under one lease.
- Serialize interface 1 identity, sweep and continuous Follow. Give the
  interface 1 worker its own linked-guitar generation check. Before changing
  modes, stop Follow and check session-off, relay-off and USB release. A
  completed sweep still needs its preset-restore and checked cleanup
  evidence before publication. Resume Follow under the same parent lease
  after a healthy sweep. Keep the parent's ALSA pump running while interface
  1 changes modes.
- Publish complete VDI presence events in order, carrying the parent
  generation, while the ALSA receiver remains open. A well-framed presence
  event can update guitar state without retiring PODxt save coverage.
  Handle both a decoded Connected notice and a late guitar identified by
  polling. Coordinate periodic identity work with the active interface 1
  session so the same interface has one owner.
- A real ALSA loss, framing gap, stale attachment, or descriptor close
  invalidates PODxt proof. On actual rig yield or cancellation, stop both
  paths and attempt both checked finalizers before relinquishing the rig
  lease. A failed cleanup blocks a successful handoff. Any later PODxt
  freshness claim needs a covered addressed read or independently verified
  catch-up. Old RAM names remain usable only as allowed address choices.

### Paired acceptance for the shared owner

1. In the production-shaped fake, start with only the PODxt and complete
   its startup bank. Introduce the first Variax through a real-shaped
   Connected notice. Repeat with a missing notice recovered through the
   watcher. Complete the checked guitar sweep and restoration in each case.
   Assert that the same PODxt observer and bank proof remain live across
   the sweep.
2. Start real-path Variax preset Follow on the same lease. After its existing
   setup, inject a physical-style selector event and verify selection in
   the Variax editor with zero outgoing device bytes during that selector
   interval. While Follow remains active, use the normal PODxt sidebar for
   2A → 2B → 2A. Require one Program Change per switch, bounded confirmation,
   the downloaded tone settings, and zero addressed, edit-buffer or bank
   dumps during the switches.
3. With Follow active, omit the disconnect notice and advance the identity
   deadline. The silent identity reply retires the old guitar generation
   without ending PODxt bank coverage. Verify the same relay again and
   require a fresh guitar generation to reuse its RAM library without a sweep.
4. Inject receive loss, stale parent and guitar generations, and failed
   cleanup for either path. Verify that old evidence is revoked where
   coverage was lost, that stale guitar events cannot select a preset, and
   that a genuine handoff waits for both checked finalizers. Verify the
   normal checked fallback following a real PODxt gap.

Native confirmation still needs the existing #275 paired-input evidence.
The read-only probe can verify concurrent input and checked release. A paired
Workbench run also needs evidence for ALSA read/write recall and the late
sweep while the exact receiver stays open.

## Existing ownership and handoff

| Boundary | Source evidence |
| --- | --- |
| PODxt input | Linux detection chooses the unique PODxt ALSA card, takes `PassiveDeviceLock`, checks the USB path/address and opens `RawMidiInput` read-only. The input owns a `File` without a lease borrow or a checked finish. Complete channel notices are carried by the detection worker under its parent attachment key. [Listener](../../src/app/detection/identity.rs#L561) · [Raw input](../../crates/line6-devices/src/transport/rawmidi/attachment.rs#L356) · [Notice decoding](../../src/app/detection/notice.rs#L412) · [Application](../../src/app/detection/mod.rs#L857) |
| Checked ALSA capture | The existing scoped capture verifies the USB, interface 0, ALSA card and MIDI node identities, checks the opened descriptor, and closes that descriptor exactly once under a borrow of `DeviceLock`. It opens with read and write access for backup capture. Reusing the verifier and checked close for the same ALSA route requires a read-only descriptor API. [Capture adapter](../../crates/line6-devices/src/transport/rawmidi/attachment.rs#L182) · [Open flags](../../crates/line6-devices/src/transport/rawmidi.rs#L87) · [Attachment verification](../../crates/line6-devices/src/transport/rawmidi/attachment/inventory.rs#L66) |
| Variax input | The editor's verified attachment includes the full device key. Its source borrows `FollowDeviceLock::rig()` to open the selected USB path and address on interface 1, then rechecks the guitar identity and listens. Release attempts session off, relay off, USB release and checked kernel-driver return. The worker keeps the lease throughout. [Editor attachment](../../src/families/variax/editor/live_attachment.rs#L3) · [Follow source](../../src/families/variax/editor/follow.rs#L1461) · [USB interface specification](../../crates/line6-devices/src/family/variax/transport.rs#L12) · [Protocol cleanup](../../crates/line6-devices/src/family/variax.rs#L436) · [Relay cleanup](../../crates/line6-devices/src/family/variax.rs#L683) · [Driver return](../../crates/line6-devices/src/transport/usb.rs#L342) |
| Contention and failed release | Both leases compete for the same rig file. A foreground request takes the active-intent lock first. The `FollowDeviceLock` failure counter can reject a concurrent foreground request in the same process after the rig file becomes available. A later request snapshots the updated count, and another process has a separate counter. The existing counter therefore provides neither a persistent failure quarantine nor cross-process checked-release evidence. [Foreground acquisition](../../crates/line6-devices/src/device_lock.rs#L82) · [Follow lease](../../crates/line6-devices/src/device_lock.rs#L444) · [Passive lease](../../crates/line6-devices/src/device_lock.rs#L552) |

The Linux interface split is statically established. Rig Check can retain
its ALSA link while claiming the guitar interface, but its Linux opens select
a card alias and a matching VID/PID independently and its ALSA link is cached
without checked finalization. The #201 notice probe also polls both input
sources under one lock and checks Variax release. It uses the read/write ALSA
link and its test card records the combined native run as pending. Those
paths establish useful precedent for polling and separate endpoint
ownership. The exact editor pair and checked two-input handoff still need
evidence. [Linux driver split](linux-transport.md#usb-matching) ·
[Rig Check transport audit](../research/rig-check/linux-macos-audit.md#selection-transfer-retry-and-release) ·
[Probe ownership and pump](../../tools/variax-probe/src/notice_probe.rs#L135) ·
[#201 test card](../test-cards/variax-notice-owner-test-card.md)

## Offline evidence and implementation boundary

- The linked-device test at this revision exercises the real lock in an
  isolated runtime directory and fake MIDI. Variax selector and knob input
  arrives while the lease is held. The second listener is refused, then a
  fresh PODxt channel notice is admitted under the passive lease. A separate
  detection fixture rejects a stale generation. [Linked and stale fixtures](../../src/app/detection/tests.rs#L635)
- The #201 fake probe exercises two input sources in one bounded window.
  Device-crate tests exercise foreground intent, cancellation while waiting,
  Variax release before foreground acquisition, rejection on a failed
  Follow handoff, and ALSA descriptor replacement and checked-close errors.
  These tests exercise their current paths. They do not establish checked
  release of both editor inputs in a combined worker. [Probe fixtures](../../tools/variax-probe/src/notice_probe/tests.rs) ·
  [Lease fixtures](../../crates/line6-devices/src/device_lock.rs#L482) ·
  [ALSA fixtures](../../crates/line6-devices/src/transport/rawmidi/attachment/tests.rs#L146)

A combined candidate can borrow one `FollowDeviceLock` and reuse the existing
transport and decoder for each route. It needs a descriptor-verified, checked
read-only ALSA adapter, a bounded polling loop, and the existing parent and
linked-guitar generation keys on their respective outputs. Revalidate the
parent before opening either input. Reject stale events after a replacement,
including a new guitar generation on the same PODxt. Route Variax selection
through the no-send editor path coordinated with #315 and PODxt programs
through the existing detection notice. A foreground request, cancellation,
replacement or failure must end polling, attempt both finalizers even if
one fails, and report that outcome before releasing the lease. Establish
the failure behavior beyond the current concurrent in-process handoff
before claiming that every foreground caller is covered.

## Bounded native test

Review one bounded read-only probe on the verified Linux PODxt Live 3.01
and Variax 600 3.10. Use the #201 pump as a reference and bind the actual
read-only ALSA descriptor and borrowed interface 1 to the same expected
USB attachment under one existing rig lease. Use only the existing Follow
identity and relay/session setup and cleanup operations. During a single
overlap window, physically change a PODxt channel, move the Variax selector,
then move the guitar volume and tone knobs after settling. Record the source
and time for each event. Cancel with both inputs open. Record the checked
ALSA close, session and relay off results, and verified interface 1 driver
return before a foreground lock-only waiter reports acquisition. A failed
or missing cleanup result leaves this prerequisite open. Keep raw captures
local and report only event and cleanup summaries.

The isolated `passive-ingress-probe` implements the bounded test
procedure with the existing routes and the shared #201 poll step. See the
[test card](../test-cards/linux-passive-ingress-owner-test-card.md). Native
verification is pending.
Production listeners retain their existing transport ownership.
