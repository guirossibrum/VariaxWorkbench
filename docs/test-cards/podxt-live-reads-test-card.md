# PODxt Live test card for #220

Use the Linux USB-enabled Workbench build and the supported PODxt Live on
firmware 3.01. Close other PODxt tools. On the PODxt, note the playing
channel, tone name and a few knob settings before starting.

1. Open the automatically detected PODxt tab. Confirm that reads are disabled
   until automatic identity verifies firmware 3.01. Verify the tone on the
   PODxt remains as it was before connection.
2. Choose **Read current tone**. Compare the name, amp, cab, Drive and tempo
   against the PODxt display. Expand **Show control values** to inspect other
   settings.
3. Choose **Read installed packs** and compare the reported packs with your
   installed set. Choose **Read globals** and compare the current channel and
   other settings you can confirm on the device. A missing reply appears as
   **No reply**.
4. Choose **Read library** and cancel partway through. Check that the partial
   list remains browseable and that the unit stayed on its playing channel.
   Repeat and wait for the full 299 entries (128 tones, 107 amp setups, and
   64 FX setups). Click several **Device library** rows and verify only the
   stored preview changes.
5. Choose **Start tuner**, pluck a string, and compare the note and deviation
   with the PODxt. Choose **Stop tuner** and verify the tuner exits. The app
   also attempts tuner cleanup when the read finishes or is cancelled. If
   cleanup reports an error, check the tuner state on the PODxt.
6. Choose **Follow the POD**. Move a knob, check the live control value, then
   put the knob back. Use the PODxt TAP switch and look for the Tap indicator
   and updated tempo. The Clip indicator appears when the PODxt reports
   clipping during normal use. Choose **Stop following** to release the rig.
7. Confirm the original channel is still playing. For a normal unplug and
   reconnect, verify the old tab disables live reads and the new attachment
   verifies its identity before accepting requests.

The first run leaves stored slots untouched. Save-notice slot refresh, incoming
program changes, mid-read disconnect, and gate denial also have fake-transport
coverage. Report the firmware, completed steps, library counts, tuner cleanup,
and any changes observed on the unit.

## #397 initial and manual Refresh

Use the USB-enabled build, PODxt Live 3.01 and the linked Variax.
Record the build, commit, firmware and redacted session log. Use TRACE to
check the request sequence. Keep the hardware on the chosen channel during
each refresh so the responses describe one playing tone.

1. Select a saved channel on the PODxt and start a fresh Workbench process.
   Confirm PODxt Model Sync reports 299 entries in bank order (128 tones,
   107 amp setups, 64 FX setups). Check the refresh operation for the pack
   query, addressed reads, and globals 17 then 28. On a clean channel,
   confirm there is no working-buffer request. Check that the stage shows
   the stored tone at the hardware's playing channel.
2. Close Workbench. Change a physical knob on the PODxt without storing and
   start a fresh Workbench process. After global 28 indicates edited, check
   for the working-buffer request. Compare the control with the PODxt and
   verify that the app marks the tone unsynchronized. Confirm the saved
   library copy still has the original control value.
3. Choose **Refresh** in the PODxt Tone Locker and decline the overwrite prompt.
   Check that the unsynchronized copy survives. Choose **Refresh** again
   and accept. Verify the pack query and all 299 addressed reads. Check
   that this refresh sends neither the two post-refresh globals nor an
   edit-buffer request. Verify the local copy uses the stored values again.
4. In Tone Locker, choose **Backup Device…** and save a new bundle.
   Confirm identity followed by reads of all 299 stored addresses in bank
   order. Check that the operation sends no pack query, global queries or
   working-buffer read. With a complete library in memory, choose
   **Get Bundle…** and save a separate export of the current Locker image.
   Confirm that the export sends no device requests.
   Disconnect and reconnect the same recognized device in that session.
   Check that the connection window reports reuse, with no sweep or
   automatic working-buffer read on return.
5. On a fresh paired startup, confirm the linked guitar waits while the
   PODxt refresh is active and starts its sweep automatically when PODxt
   Model Sync finishes. Check that the refresh operation records pack,
   library and applicable post-refresh phases. Refresh and **Backup Device…**
   issue no channel selections, working-buffer writes or stores.
   **Get Bundle…** exports the in-memory library without device traffic.

`L6Librarian.Init` and `actionPerformed` expose and dispatch Refresh in
the shipped editor. `L6EditorApp.RefreshDevice` invokes the refresh path.
The reference methods below it include `L6PODxtDevice.OnInit` and
`UpdateInstalledPacks`,
`L6PatchManager.RefreshBundle`,
`L6SharcTonePatchManager.RequestDeviceBank` and `RequestPatch`,
`L6SharcToneEditor.OnPostRefresh`, `L6SharcToneDevice.QueryCurrentProgramNumber`
and `QueryEditedState`, and `L6PatchManager.RequestEditBuffer` and
`SetCurrentPatchData`. Line 6 Edit's `L6EditorApp.BackupDeviceTask` calls
`L6PatchManager.RequestBundle` to read the stored banks and save a separate
bundle. It skips the first-refresh probes. The approved #306 silence
recovery and attachment checks still govern retries and ambiguous replies.

## #390 physical PODxt notifications

Use the verified PODxt Live 3.01 attachment with the tone bank downloaded
and the app in Live mode. Use a build containing #438, which enables
GUI notification reads. The notification test can run with automatic draft
replay disabled. Save checks require a verified backup, a restore
procedure and the selected test slots.

1. Select two clean, saved channels rapidly on the PODxt. Check that the
   sidebar and playing tone follow the hardware. The app should send neither
   a Program Change nor a current-tone read for either physical selection.
   Click a covered, clean sidebar channel and confirm that the #386 flow
   sends one Program Change before the selection is displayed. An echo
   from the PODxt must cause no further sends.
2. Move Drive, Volume and the wah pedal. Drive and wah update the editor's
   values and the unsynchronized local tone. Volume changes the displayed
   value without marking the tone unsynchronized. Turn the tuner on and
   off on the PODxt and check the mode indicator. Route the expression
   pedal to Tweak and check that its selected control moves. If the PODxt reports
   clipping during normal use, check the Clip indicator. These events
   send no requests. Tuner pitch polling belongs to the separate tuner
   popup test.
3. Use Tap and recall an FX setup on the PODxt. Check one current-buffer
   request per event and the updated tempo, NOTE controls or recalled FX
   settings after the dump. Change a model that redraws dependent controls
   and check one current-buffer request. A Cab change updates the controls
   from incoming values without a read.
4. With store available, save to the selected test tone and FX
   test slot from the PODxt. Check the single addressed read after 2.5
   seconds, the refreshed slot and the cleared unsynchronized state.
   A tone save selects the saved destination. An FX setup save leaves
   the active tone selected. For an approved amp setup save, the app
   updates an existing local setup without reading the stored address.
   Restore the test slots using the approved procedure.
5. Check [automatic draft replay availability](../switch-state.md) for the
   build under test. On a build with replay disabled, select the channel of
   a retained local draft on the PODxt. Confirm that the draft remains
   available locally and the editor sends no Program Change or draft replay.
   On a build with replay enabled, use the separate
   [PODxt Live draft replay test card](podxt-draft-replay-test-card.md).
   Physical selection of the edited channel sends one `03 74` working-buffer
   frame through the held session before the editor displays the draft, with
   zero outgoing Program Changes.

This trace follows `L6SharcTonePatchManager.OnPC`, `OnCC` and `OnSysex`,
`L6Editor.OnMIDIPatchChange`, `OnMIDIParamChange` and `OnMIDISave`, and
`L6SharcToneEditor.OnParamChange`, `OnTapTempo`, `OnFXSetup` and `OnMIDISave`.

`L6MIDIManager.BeginShortMessageTracking` and `TrackPC` explain the short
messages queued during patch selection. The last tracked PC supersedes
earlier queued CCs.
