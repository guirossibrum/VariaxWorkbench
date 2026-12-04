# Variax Follow owner test card

Owner acceptance for [#202](https://github.com/guirossibrum/VariaxWorkbench/issues/202)
is pending. Use the verified Variax 600 3.10 tab through the supported PODxt Live.

For [#322](https://github.com/guirossibrum/VariaxWorkbench/issues/322), use
the [macOS paired run](#macos-paired-run) with a PODxt-only start.

**Refresh prerequisite.** Before checking slot selection, use **Download from
guitar…** on the Variax tab (the library Refresh) and wait for the full 12-bank
download. If the tab already shows **Downloaded on this connection**, use that
download. A **Saved guitar download** or imported backup is a historical copy
that you can browse and edit offline. Save any edits you want to keep before
replacing it with a fresh download. Make a local edit in the current download
to verify that Follow preserves it.

1. After identity verification, confirm **Follow selector** starts automatically.
   Move the model knob and pickup selector. Compare the
   guitar preset indicator and the selected bank and slot. The indicator waits
   for the first preset message, and the editor selects a clean slot after about
   300 ms or an edited slot after about one second.
2. Move the volume and tone knobs after the slot settles. Compare the knob
   movements with **Observed volume** and **Observed tone**. Check that the
   editor tone position follows the guitar when **Save tone-knob position**
   is selected. When it is cleared, only **Observed tone** follows the knob.
   Confirm unrelated local edits are retained. In a build approved for live
   editing, repeat with **Live editing** enabled.
3. Record any **Clip** indicator or **DSP Overload** alert that occurs during
   normal playing. Acknowledge an overload alert once. Record any MIDI queue
   overflow from the session diagnostics.
4. Turn **Follow selector** off and check that further knob movements leave the editor
   view alone. Turn Follow back on before the disconnect check.
5. Note the selected slot, then unplug the VDI cable while the PODxt stays
   connected. Record whether the editor reports the disconnect and stops
   Follow. If the PODxt sends no notice, turn Follow off and use **Refresh
   guitar** on the PODxt tab to detect the disconnect. Reconnect and let
   identity verification finish. Follow should resume if its checkbox was
   left on. If you turned it off, turn it back on after verification.
   Confirm that the earlier library is labelled **Saved guitar download**,
   with the same selected slot and local edit. Move the selector and then the
   tone knob after the preset settles. The guitar preset indicator and
   **Observed tone** should report the new guitar values while the historical
   library keeps its offline selection and saved tone settings. Save any
   edits you want to keep, then use **Download from guitar…** again. Confirm
   **Downloaded on this connection** and repeat steps 1 and 2 with this download.
6. With Follow on, run Device Check, download the guitar library, and
   perform an ordinary PODxt read. During each handoff, the Follow strip
   keeps the last observed values, and a longer hold shows a pause notice.
   The lower editor should stay in place. When the operation releases
   the rig, move the selector and both knobs again and check that the
   editor and live percentages resume tracking. In separate builds approved
   for live editing and stores, check the same handoff for those operations.
   An unknown store outcome must leave Follow stopped.
7. With Follow on, close the Variax tab. **Refresh guitar** on the PODxt tab
   should be able to use the rig.

Follow opens the verified attachment for a G3 read session. It sends no
preset changes, preset edits or store commands.

## macOS paired run

Use the reviewed macOS USB build. In **Help → Diagnostics**, confirm the
log is available at TRACE. Record the build number, full source SHA and
macOS version. Start with the PODxt Live connected by USB and playing clean
channel 2A. Note the guitar's starting selector position and leave VDI
unplugged. The paired routes are `mac_podxt_interrupt` and
`mac_variax_via_podxt_usb`. Note the approximate time of each cable or
control action and what the PODxt display, guitar controls and Workbench
show before and after it.

1. **Start with PODxt only.** Wait for the startup tone bank to finish.
   Confirm the PODxt display and Workbench both show 2A. The session must
   record a fresh PODxt library before first verifying the guitar.
2. **Plug in VDI.** Wait for automatic identity verification, the complete
   read of 60 presets and 12 bank names, starting-model playback and Follow.
   Note whether a Connected notice or fallback discovery was observed.
   Match the visible result to the guitar sweep, playback, checked release
   and publication. The guitar should return to its starting model. Record
   any failed playback, interrupted read, or need for manual Refresh as
   incomplete automatic sync. From the fresh PODxt startup bank through
   first VDI attachment, the guitar sweep and verified Follow, check the
   PODxt interface-0 receiver records. A `Continuity/Failed` outcome,
   `UsbInterfaceRelease` or a new `UsbClaim`/`Open` fails paired
   continuity, even if the guitar sync completes. Routine interrupt rearming
   keeps the same claim. If the trace is incomplete for this interval, leave
   paired continuity unverified.
3. **Move the guitar selector once to a named clean preset.** Leave the
   PODxt and Workbench selection controls alone during the move. Note the
   guitar selector position and the settled Workbench bank and slot. Match
   the two to an incoming preset on the active Variax Follow operation.
   Require an applied selection and no outgoing MIDI in the marked interval.
   An app-initiated selection or a linked change from a PODxt channel switch
   cannot establish physical guitar Follow.
4. **Click 2B, then 2A in the PODxt sidebar.** After each click, note the
   physical channel and the editor channel and tone from the startup bank.
   Match each accepted click to one sent Program Change and the applied
   selection. A received Program Change can be an echo. Check for
   `retained_route` evidence and review the whole switch interval for zero
   addressed or edit-buffer tone reads, zero bank rereads and no receive gap
   or reopen. A successful click after a gap cannot establish continuous
   paired coverage.
5. **Unplug and replug only VDI.** Keep PODxt USB connected and Workbench open.
   Note any verified detach, loss of verification, and the return of the same
   guitar. Identity silence alone cannot establish detach. Confirm Follow
   resumes without a new sweep. Device connections shows **Earlier session
   library · source guitar unverified** for the retained library. In TRACE,
   match the unchanged `session_library_reused` outcome through `caused_by`
   to the fresh guitar sweep from step 2 in this session. A new sweep or
   fresh-library result during the return fails the reuse check. Use
   **Download from guitar…** only as a separate Refresh after the paired run.
   From just before VDI unplug through verified Follow after replug, apply
   the same PODxt interface-0 checks as in step 2. A `Continuity/Failed`
   outcome, interface release or new claim/open fails paired continuity.
   An incomplete trace leaves it unverified, even if the library is reused.
6. **Quit normally.** Match the Quit operation to successful checked
   releases for both Variax and PODxt, then an applied Quit and a normal
   session end. Record a failed or missing release, interrupt quarantine,
   or uncertain rig state as such. A closed window alone cannot establish
   checked release.

Use **Open log folder** in Diagnostics to locate the TRACE JSONL. After Quit,
keep all segments of the run together, from session start through session
end. Match the recorded times to the same session ID, endpoint, operation ID
and child operations. Missing segments or dropped records in the relevant
window leave claims of zero traffic or continuous coverage unverified.
Keep the original trace local and report the observed outcomes and operation
IDs on [#322](https://github.com/guirossibrum/VariaxWorkbench/issues/322).

Ordinary sidebar selection sends one Program Change without querying globals
17 and 28. Use the [separate read-only evidence card](podxt-recall-evidence-test-card.md)
for numerical global replies. Addressed save delivery requires separately
approved evidence under that card. The paired run needs no deliberate store.

## Build 554 failure evidence

The Linux journal records interface detach and reattach during a normal
handoff too. Those entries alone leave the failing Follow stage unresolved.

If the failure recurs, click the Follow error and use **Copy Follow error**.
Record the complete text, the build and time, what you were doing just before
it appeared, whether **Live editing** was enabled, and any simultaneous rig
operation. Note whether the strip was starting the listener, waiting for the
rig or for a preset change, or paused. If the listener stays open but the
selector does not track, record whether the guitar preset indicator, slot
selection, and observed knobs each updated after the selector moved. Include
the matching journal interval if available.

## Linux shared rig lease

Variax Follow reads USB interface 1. PODxt physical channel notices use
ALSA raw MIDI on interface 0 and need the same exclusive rig lease.
Simultaneous tracking remains pending. Record which listener is active if
guitar tracking waits or PODxt channel movement is missed. The
[roadmap](../roadmap.md) records the transport dependency.

## Workbench 1.75 selection behavior

- **Guitar to editor.** Static inspection of `L6VariaxPatchManager.OnPC`
  and `OnSysex` shows both program notification paths reach the same
  bank/position filter. `PCFilterThread` waits 300 ms for a synchronized
  destination or 1 s for an unsynchronized one. The tone controller uses
  a separate 250 ms post-program settling check. Linux Follow uses the
  short program and CC messages observed on the guitar interface.
  The original wrapped handler is static reference evidence. Its use on
  the Linux guitar interface remains unverified.
- **Editor to guitar.** Workbench uses `L6VariaxEditor.SetCurrentPatch`
  for bank/position controls. `SendEditBufferOrPC` recalls a synchronized
  stored slot by program change or loads the unsynchronized model into
  the working buffer. That direction belongs to [#204](https://github.com/guirossibrum/VariaxWorkbench/issues/204).
  The [#275](https://github.com/guirossibrum/VariaxWorkbench/issues/275)
  Follow path observes guitar-side changes and reflects saved tone in the editor.

## Tuning override evidence

- **Static fact.** Workbench 1.75 `L6VariaxMIDITranscoder.DecodeCCParamChange`
  passes CC 84 to `HandleTuningOverride(value != 0)`. The
  `L6VariaxPatchManager.OnSysex` handler for `03 07 0D 02` defines subtype 0
  for program and subtype 1 for tone. It provides no tuning-override subtype.
- **Observed.** The existing Variax 600 knob captures contain CC 7 and CC 79.
  They contain no confirmed guitar-side CC 84. The PODxt Live's own CC 84
  is assigned to AMP/COMP in the PODxt controller map.
- **Static fact.** The traced callers of the 3.10 controller-send helper
  at `P:0x14A1D` pass 7 or 79. The legacy image returns without acting on
  the override query, and its supported tuning path is per-preset.
- **Inference.** No ordinary Variax 600 control is expected to emit tuning
  override over this route. **Unknown.** The physical source, if any, of a
  tuning-override CC 84 on the Variax 600/PODxt Live rig remains unidentified.
- **Offline check.** Fake Follow input with CC 84 value 127 and then 0
  displays “Guitar: alternate tuning on” and then “…off.” The saved
  tuning, file bytes and undo history stay unchanged.

See the [Variax 300/600 capability audit](../reference/variax-300-600-capabilities.md)
for the traced legacy tuning path.
