# PODxt Live linked Variax controls (#392)

## Original editor

In Line 6 Edit 3.06, the PODxt Live branch of the `L6SharcToneEditor`
constructor enables its bottom panel. `SetupBottomPanel` offers (no Variax),
Variax 300/500/700, Variax Acoustic and Variax Bass. 300/500/700 is the
original label for the electric family used here with the Variax 600.
`SetCurrentVariaxFamily` remembers the displayed panel in the editor's
preferences. `UpdateVariaxPanel` shows the selected family controls.
Picking a panel leaves the tone's saved family and other fields intact.

| Panel | Controls in the shipped editor | Scope of this delivery |
| --- | --- | --- |
| (no Variax) | No linked controls | Local panel selection |
| Variax 300/500/700 | Model and Tone | Local file edits and closed playing-buffer sends for the supported electric family |
| Variax Acoustic | Model, Mic Pos and Comp | Local panel and file controls |
| Variax Bass | Model, Blend, Bass and Treble | Local panel and file controls |

`SetupBottomPanel` constructs two additional panels whose families have no
picker entry. The on-wire family field has an encoder case for wrapped CC 101
and no control in this picker.

The electric model choices come from the association in
`L6AX3ParamFormats.Init`, including ordinal 0 for **(Don't Control)**.
`L6SharcToneEditor.OnParamChange` uses `L6Editor.HandleParamChange`, then
`L6PatchManager.ChangeParam` and
`L6SharcTonePatchManager.SendDeviceParamChange`.
`L6SharcToneMIDITranscoder.EncodeParamChange` calls `WrapVariaxMessage`
once per changed value.

| Electric control | Original wrapped CC | Payload byte in the playing tone |
| --- | --- | --- |
| Model | `F0 00 01 0C 03 10 00 78 vv F7` | 152, ordinals 0–110 |
| Tone | `F0 00 01 0C 03 10 00 79 vv F7` | 153, raw value 0–127 |

The original editor does not request a merge, pack query, tone read-back,
channel change, or store for either gesture. The Workbench route carries
the normal attachment identity, rig lease and checked release. The displayed
playing tone is updated from the sent value. A separate observation is
needed to establish the effect on the physical rig.

## Owner acceptance

This card is for a separately approved owner run on the PODxt Live and
Variax 600. The #392 switch stays closed in ordinary builds. Prepare a
reviewed owner-test build for this procedure only after direct approval.
Use the verified library backups and separately approved edit-buffer restore
procedure. The owner runs the device steps.

1. Start on the known playing PODxt tone linked to electric F-T-Model 1
   (ordinal 10) and confirm the Variax 600 shows the expected Telecaster.
   Record the current channel, playing model ordinal and linked Tone value
   and the guitar's current metadata. Use the approved read-only observations
   separately from the editor gesture.
2. Open the family picker and select None, Acoustic, Bass and Electric.
   Confirm the expected panels appear. Verify that the picker makes no
   device send and that the channel and starting link remain intact.
3. With Electric selected, choose F-Spank 1 (ordinal 15). Verify the session
   records the linked Model edit and the stage shows the new model. The
   offline transcript establishes the wrapped CC 120 frame. Verify on the
   rig that the PODxt playing edit buffer reflects the new linked model and
   that the guitar changes to Spank. Verify there is no additional PC or
   store. If either physical observation fails, stop further test changes
   and follow the approved restore procedure.
4. Change the electric Tone control by a small, reversible amount. Compare
   the recorded Tone edit to the wrapped CC 121 transcript and verify the
   resulting PODxt edit-buffer value and the expected guitar response. Verify
   the channel stays the same and the saved tone remains unchanged.
5. Restore the starting linked Tone value and F-T-Model 1 through the
   approved edit-buffer procedure. Verify the original playing state and
   guitar metadata independently. Record the transport, firmware, outcome
   for each control and restore outcome.

The earlier bounded #232 owner probe accepted the wrapped writes on USB
while both the guitar metadata and PODxt tone stayed byte-identical. Treat
a successful host write as transport evidence only. [Prior owner results](podxt-variax-relay.md)
