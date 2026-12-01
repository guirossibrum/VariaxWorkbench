# PODxt Live usability review

[#268](https://github.com/guirossibrum/VariaxWorkbench/issues/268) compares the
same synthetic **Studio Signal** `.l6t` in Line 6 Edit 3.06 and Variax Workbench.
Both apps opened the file offline. Line 6 Edit ran in a copy of the local Proton
prefix with a synthetic device tree, a private network namespace, and a
temporary X display. The comparisons and original application screenshots
are local review artifacts.

## What makes the editor slower to use

| Task | Line 6 Edit 3.06 | Workbench | Proposal |
| --- | --- | --- | --- |
| Compare settings across blocks | The 734 × 603 editor puts amp, A.I.R., dynamics, effects and EQ on one screen. | The stage gives one block most of its space. Comparing delay feedback with reverb mix requires switching blocks and remembering the other value. | Keep the stage and selected-block editor. Add an optional compact overview with model, state and key values for each block. |
| Find the amp and its values | Amp, cab, mic, Room and the six amp knobs share one area. Values use percentages for the amp and appropriate units for timing, frequency and gain. | The six large amp knobs are easy to target. Room sits in a disclosure and the signal chain doesn't summarize values. | Bring Room beside cab and mic. Keep percent on amp knobs and use Hz, ms and dB where applicable. The captured original shows 50%, so a 0–10 conversion would change the reference scale. |
| Identify what is being edited | The title names the open tone, and the librarian separates file and device selections. | The status, tone name, and source are on separate lines. A file copy and the current edit buffer can be hard to distinguish at a glance. | Put **Playing 1B**, **File**, or **Library backup** alongside the tone name. Put the unsynchronized mark on both the playing header and its saved position. |
| Browse and transfer | Tone Locker keeps the file browser, selection info and PODxt banks side by side. The transfer buttons label the direction and whether the scope is one item or a bundle. | Tone Locker opens below the editor. Its file and device lists have less vertical room, and transfer actions compete with editing controls. | Give the librarian a workspace of its own, with two persistent lists, a small selection summary, and explicit source and destination for transfers. |
| Select a channel and send an edit | The librarian offers Load and Edit for a selected device entry. The code routes that operation through `L6EditorApp.OnLoadDevicePatch`. The transfer controls in the offline capture are disabled. | Live editing changes what a channel click does. Read, recall, send to the playing buffer and store are distinct actions, but the channel row doesn't explain the destination before a click. | Separate **Preview** from **Recall on POD**. Keep **Send to edit buffer** and **Store to slot** next to the playing context, with the existing gates and confirmations. |

The [stage and librarian mockups](../podxt-268-mockups.html) propose these changes
for owner review. The offline captures establish layout and labels. The
channel-selection flow is code-derived, and the comparison did not exercise
a live recall, send, or store. CustomTone was a separate online service.

## Unsaved playing tones on PODxt Live

This is a static trace of the Windows and macOS Line 6 Edit 3.06 Java
implementations for [#242](https://github.com/guirossibrum/VariaxWorkbench/issues/242)
and [#268](https://github.com/guirossibrum/VariaxWorkbench/issues/268).

- On its initial refresh, `L6SharcToneEditor.OnPostRefresh` queries the current
  program and the hardware edited flag. `L6SharcToneDevice.QueryCurrentProgramNumber`
  uses global 17 and `QueryEditedState` uses global 28. If the flag is set, the
  editor reads the playing buffer and uses `L6PatchManager.SetCurrentPatchData`
  to import its model data into the local channel copy and mark that copy
  unsynchronized. The import call does not send the buffer or store a channel.
- Edits in the editor also mark the channel's local copy unsynchronized.
  `L6Editor.SetCurrentPatch` and `L6PatchManager.SendEditBufferOrPC` select clean
  destinations by Program Change and send unsynchronized destinations from the
  local copy into the temporary playing buffer. The incoming program event
  path can reapply that local copy after a physical channel selection.
- `L6EditorApp.Quit` warns about unsynchronized local tones. Explicit
  synchronization controls write saved memory.

On Build 565, the owner verified that Workbench relaunch reads the PODxt's
existing unsaved playing buffer. Restoring saved 2A on the PODxt removed
the unsynchronized marker and restored ordinary app channel switching. The
Workbench fix tracks the hardware playing buffer, saved slot and in-session
draft separately. It targets a verified switch that preserves the outgoing
tone as a draft where possible. Native automatic draft replay remains under
the separate owner acceptance procedure.


### Cached clean recall checkpoint

The Windows and macOS 3.06 decompilations agree. `L6SharcToneDevice.QueryGlobalValue`
sends command 87 (hex `57`) with the global ID and waits up to 100 ms. Global
17 supplies a program index. Global 28 supplies the device's edited flag.
`QueryEditedState` treats a missing reply as false. Saved-slot freshness
requires independent evidence. The synchronized destination path in
`L6PatchManager.SetCurrentPatch` calls
`L6SharcTonePatchManager.ChangeDeviceProgram`, which sends a single Program
Change on the tone bank. PODxt Live uses offset 0. Unsynchronized in-memory
copies follow a separate edit-buffer path in the original application.

On Linux, the startup reader can download 128 addressed tones through the
exact-generation PODxt Live 3.01 ALSA receiver. It binds the bytes for each
slot to that receiver's save window. The same descriptor, MIDI assembler,
observer and rig lease remain in use between selections. The adapter checks
ALSA input overrun counts before sends and after reads. A positive count or
a failed status check prevents using the retained observation. The stream
also ends on framing loss, detach, an attachment change or a handoff which
closes the descriptor. A reopened endpoint needs a new covered download to
provide the same proof.

When both slots are proved and the last known playing model matches the
saved source, the request sequence is identity, global 17, global 28,
Program Change, global 17, global 28. The existing bounded 400 ms load
interval receives MIDI before the destination probes. Preset settings for
the stage come from the downloaded destination. The app confirms channel,
edited state, generation and coverage before publishing the selection.
The stage shows “Select channel…” during confirmation. The Linux sidebar
script takes the managed startup download path and clicks 2B, then 2A.
It checks all 129 startup requests and the subsequent two groups of six,
with zero addressed tone, edit-buffer or bank dumps and zero stores in
the switch interval.

A save affecting either slot or a gap makes the relevant bytes ineligible.
The sidebar identifies downloaded names that need verification and uses the
existing addressed recall and checked close. A dirty or changing source
uses the existing outgoing-draft and confirmation path. If verification
fails after a Program Change, the app keeps the last verified snapshot,
marks it for resync and requires a checked playing-tone read. It sends no
second Program Change. An outstanding reply or a failed close requires
reconnection. On a known, verified PODxt return, the prior RAM names
remain available as channel addresses. Live selection checks the saved slot
and playing tone on the new generation. The RAM list requires no automatic
bank download and supplies no freshness evidence. An unknown replacement
gets its own library.

Paired Linux startup completes its guitar sweep before starting the PODxt
bank. The exact ordered receiver runs the periodic VDI identity check under
its existing rig lease without closing ALSA. After a healthy check it
revalidates the attachment and samples the enabled loss counter. The
combined script advances two idle deadlines before the first ordinary
sidebar selection and one between selections. The same receiver covers
both switches. Preset Follow
waits during the startup handoff and contends passively afterward. An
independent foreground operation can still take the shared rig after
checked close. Any real release or loss ends coverage.

Linux owner acceptance needs the physical 2A → 2B → 2A transition and a
normal sidebar operation capture showing one Program Change per switch,
global 17 matching the hardware, reliable global 28 on clean and dirty
buffers, and no dumps in the switch interval. It also needs evidence of
save notification delivery on the same descriptor, ALSA loss reporting,
and fallback when the rig is yielded or the attachment is replaced. The
headless scripts exercise these decisions with synthetic MIDI. The kernel
status ABI check covers the local x86-64 headers. Native operation remains
unverified.

macOS uses its checked fallback. Its interrupt-completion prerequisite is
tracked separately below. It needs verified callback ownership, ordered
receive or explicit gaps through handoff, and independent native evidence
for channel and edited-state replies.
[Owner acceptance](https://github.com/guirossibrum/VariaxWorkbench/issues/242#issuecomment-7242058846)

### macOS ordered receive audit

The macOS opener can hold one exact handle across an in-process handoff.
`open_ready_attachment` requires a single ready registry record with both
interfaces published, then matches registry entry ID, physical path and
USB address against the selected native device. The active descriptor must
match interface 0, alternate setting 1, with 16-byte interrupt transfers
on IN `0x84` and OUT `0x03`. Both interfaces must be free of a kernel driver.
The claim is non-seizing and runs under the same rig arbiter as Variax.
[*Exact opener*](../../crates/line6-devices/src/transport/usb/macos.rs),
[*claim and checked release*](../../crates/line6-devices/src/transport/usb.rs),
[*PODxt descriptor*](../../crates/line6-devices/src/transport/usb/podxt.rs)

- **Passive Follow.** The macOS editor holds a yielding `FollowDeviceLock`
  and reads interface 0 through `with_platform_link`, which selects by
  path and address and checks release. It applies complete save notices
  from passive polls, settles the latest Program Change and ends save
  coverage before its checked playing-tone read. Yield, cancellation and
  close also end coverage. A successful read stays private until cleanup.
  [*Follow lifecycle*](../../src/families/podxt/editor/live_panel/follow.rs)
- **Addressed reads.** `start_read` pauses Follow. The managed tone-bank
  download waits for its own rig lease and uses the exact-generation
  opener. Other read commands use the existing separately owned link.
  Stored dumps have no embedded slot address, so the bounded request/reply
  exchange assigns each result to its requested slot.
  [*Workbench read dispatch*](../../src/families/podxt/editor/live_panel.rs),
  [*Device read exchange*](../../crates/line6-devices/src/family/podxt/live_read.rs)
- **Ordinary sidebar recall.** The editor pauses Follow and takes a foreground
  rig lease before opening the verified generation. Checked recall reads the
  playing buffer and the addressed source and destination as needed, then
  validates the switch and readback. Interface release is checked before
  publishing a result. The ordered `Dispatch` is wired into Linux only.
  [*Checked editor dispatch*](../../src/families/podxt/editor/live_panel/edit.rs)

**Transfer contract missing.** On Darwin, libusb submits an interrupt IN
read with `ReadPipeAsync`. A libusb deadline cancels via `AbortPipe`. In the
completion race, Darwin can count data from a successful IOKit completion
while the libusb timeout flag makes the status `TIMED_OUT`. The synchronous
C API reports the status and actual length separately. The vendored
`rusb::DeviceHandle::read_interrupt` exposes the count on success and
on certain interrupted results, and drops it on timeout.
`UsbInterfaceLink::read` then reports that timeout as an empty poll. A quiet
poll and a timeout which discards a save or a fragment are indistinguishable
to the assembler and save observer. The same registry generation, claim
and application session cannot establish continuity through that poll.
[*Darwin completion and cancellation*](../../third_party/usb/libusb1-sys-0.7.0/libusb/libusb/os/darwin_usb.c),
[*libusb timeout processing*](../../third_party/usb/libusb1-sys-0.7.0/libusb/libusb/io.c),
[*synchronous transfer outputs*](../../third_party/usb/libusb1-sys-0.7.0/libusb/libusb/sync.c),
[*Rust interrupt wrapper*](../../third_party/usb/rusb-0.9.4/src/device_handle.rs)

A receiver needs an ordered completion contract on the exact claimed
endpoint. A scheduler deadline must distinguish a still-owned read from a
terminal completion or cancellation. Each completion must deliver its
authoritative bytes once, in stream order, or report a coverage gap before
work is admitted or a freshness result is published. Yield to Variax
requires quiescing the receive operation, accounting for its terminal
completion and checking interface release before handing off the rig.
When a gap cannot be reconciled, the old slot proof expires. The current
blocking API supplies neither the required progress distinction nor proof
that abort/reopen catches up missed saves. The checked owned fallback and
closed native cache admission are the current product behavior.

Run the two scripted cases without a device:

```sh
cargo test --offline --all-features --manifest-path crates/line6-devices/Cargo.toml \
  interface_zero_timeout_cannot_distinguish_a_late_packet_from_silence
cargo test --offline --all-features --lib \
  sidebar_checks_the_addressed_slot_after_a_quiet_mac_follow_release
```

The first injects an empty timeout and a timeout with a complete save in the
native buffer. Both yield an empty poll. Successful delivery of the same
bytes identifies the saved slot. The second drives the macOS Follow loop
with that empty poll and then clicks the ordinary sidebar row. A test-only
bank proof expires at Follow release even though no save was delivered.
The actual sidebar transcript requests addressed data, confirms readback
and waits for checked close before publishing. The tests model the
completion race and the checked fallback offline. The rig timing and
reliable global 17/28 replies still require physical evidence.


### macOS interrupt completion prototype

The prototype's scripted tests now exercise the [production receive core](../../crates/line6-devices/src/transport/usb/macos/interrupt.rs). Its scripted backend receives the existing
PODxt interface-0 endpoint and packet size. One ticket at a time owns the
interrupt read. A scheduler deadline leaves that ticket and the MIDI
assembler in place. Only a matching terminal completion retires the ticket.
Successful short or empty packets use the actual count. Where a timeout or
cancellation has a trustworthy count, the counted prefix is delivered before
a gap. Cancellation, detachment, invalid counts, stale callbacks and backend
failures end coverage. Once coverage is lost, a late callback can retire an
outstanding read, but it cannot repair freshness. The tests use the existing
PODxt status normalization and MIDI assembler to reconstruct a split save,
and model discarding incomplete framing at a gap.

The shortest native path is a private async adapter inside
`transport/usb`, using the exact-generation `open_ready_attachment` link
and its existing rig borrow. It can use `DeviceHandle::as_raw`,
`DeviceHandle::context` and the vendored `rusb::ffi` bindings. Allocate one
interrupt transfer and a stable buffer and callback record, then submit with
a zero **transfer** timeout. Drive the existing libusb context with bounded
**event** waits. Unrelated events can return early, so wait until this
transfer publishes a completion or the scheduler's deadline is reached.
Callback state must be synchronized because another event handler on the
global context can dispatch it. Copy the status and signed `actual_length`
from the terminal callback into the record and check the count against the
buffer before use. The synchronous C API can return the count but cannot
leave the same transfer in flight when a scheduler wait expires.
[*Rust handle*](../../third_party/usb/rusb-0.9.4/src/device_handle.rs),
[*libusb bindings*](../../third_party/usb/libusb1-sys-0.7.0/src/lib.rs),
[*event and transfer handling*](../../third_party/usb/libusb1-sys-0.7.0/libusb/libusb/io.c)

Darwin interrupt submission uses `ReadPipeAsync`. Cancellation uses
`AbortPipe` for the whole endpoint, so use one outstanding receive on that
pipe. A queued cancel or a `NOT_FOUND` result leaves the transfer owned
until its terminal callback has been accounted for. Darwin credits lengths
for IOKit success, underrun and transaction timeout. A libusb timeout flag
can replace the success status after bytes were credited. A zero
`actual_length` on an aborted or timed-out status is insufficient evidence
of continuity. Detach, stall, overflow and other errors make the buffer
unsuitable for ordered ingress in this adapter.
[*Darwin backend*](../../third_party/usb/libusb1-sys-0.7.0/libusb/libusb/os/darwin_usb.c)

Stop submissions before requesting cancel. Drive completion while retaining
the transfer, callback record, claimed link and rig lock. Observe the
terminal result and wait for callback access to end before freeing the
transfer and invoking the existing checked `finish`. An event-pump error,
cancellation error, or drain deadline without a terminal callback provides
no evidence that the native resources can be released. The prototype
rejects checked release in that state. Native ownership on abandonment
still needs implementation and verification. The Linux fixture verifies
that the existing rig lock stays held through terminal drain and checked
release. Once the link is released, subsequent observation starts a new
epoch.
[*Checked release*](../../crates/line6-devices/src/transport/usb.rs),
[*Rig lock*](../../crates/line6-devices/src/device_lock.rs)

Run the scripted completion cases offline:

```sh
cargo test --offline --all-features --manifest-path crates/line6-devices/Cargo.toml \
  transport::usb::macos::interrupt::tests
```

The prototype uses synthetic completions and does not call libusb. This
checkpoint verifies the Rust state machine on Linux and traces the pinned
Darwin source. Building the USB-enabled Apple silicon target requires an
Apple SDK. Native callback lifetime, timing, checked release and physical
save continuity remain unverified. The product continues to use its
existing Follow, read and recall routes with native cache admission closed.
