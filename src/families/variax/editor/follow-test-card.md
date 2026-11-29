# Variax Follow owner test card

Owner acceptance for [#202](https://github.com/guirossibrum/VariaxWorkbench/issues/202)
is pending. Use the verified Variax 600 3.10 tab through the supported PODxt Live.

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
[roadmap](../../../../docs/roadmap.md) records the transport dependency.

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

See the [Variax 300/600 capability audit](../../../../docs/variax-300-600-capabilities.md)
for the traced legacy tuning path.
