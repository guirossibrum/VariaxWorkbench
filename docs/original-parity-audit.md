# Original editor functionality for release 1.0

## Release 1.0 readiness

Historical review baseline **f68a410f55f9669b18ba6b44580dc0ea4929e015**.
Later rows record work after that commit.
The 32 action rows contain **18 Match**, **4 Approved deviation** and
**10 Open**. The two additional release deliverables below are both
**Open**, for **18 Match, 4 Approved deviation and 12 Open** across the
review. Supporting evidence sections inherit their action-row status.
These counts describe source and offline evidence. Native results are
tracked separately.

| Open item | Remaining work |
| --- | --- |
| V11 | Verify Variax connected audition and playing-entry replacements. [#402](https://github.com/guirossibrum/VariaxWorkbench/issues/402) |
| S01–S04 | Finish file adoption, Save/Save As, New defaults and current-patch clipboard behavior. [#401](https://github.com/guirossibrum/VariaxWorkbench/issues/401) · [#402](https://github.com/guirossibrum/VariaxWorkbench/issues/402) |
| S05–S07 | Finish connected replacement audition and remaining grouped transfer and export cases. Verify native Variax browser interactions. [#402](https://github.com/guirossibrum/VariaxWorkbench/issues/402) |
| S08 | Verify the remaining AskSave and browser-close transitions. [#401](https://github.com/guirossibrum/VariaxWorkbench/issues/401) · [#402](https://github.com/guirossibrum/VariaxWorkbench/issues/402) |
| Help pictures | Replace the marked placeholders. [#407](https://github.com/guirossibrum/VariaxWorkbench/issues/407) |
| Linux Flatpak | Build, verify and run the owner install/USB test. [#408](https://github.com/guirossibrum/VariaxWorkbench/issues/408) |

CLI coverage is checked in the shared registry. The owner exemptions
are on master for 13 desktop-only gestures and 37 catalogue capabilities.
Live POD audio, the HD500X record route, HD/JTV onboarding and guitar
audio remain tracked. [CLI coverage](cli-coverage.md) ·
[#366](https://github.com/guirossibrum/VariaxWorkbench/issues/366) ·
[#372](https://github.com/guirossibrum/VariaxWorkbench/issues/372)

The action rows identify gated software paths and hardware test cards.
Native acceptance remains pending.

Audit baseline **b7bb7ea2852e3225b6a3c566c93885217c03ddd6** (Build 691).
References are Line 6 Edit 3.06 with PODxt Live and Variax Workbench 1.75 with
Variax 300/600, using the local Windows Java decompilations. The shared
`L6Editor`, `L6EditorApp`, `L6Librarian` and `L6PatchManager` paths apply to
both unless a row names a family branch. This is a static audit, corroborated
where indicated by existing reference transcripts and fake transports. Native
ordering, sound and persistence require separate hardware evidence. The
[release gate](product-vision.md#release-10-parity-gate) and
[owner's selection flow](https://github.com/guirossibrum/VariaxWorkbench/issues/386#issuecomment-7257167070)
govern the comparison. The [third selection trace](https://github.com/guirossibrum/VariaxWorkbench/issues/386#issuecomment-7257244277)
supersedes the earlier interpretation of repaint.

**Match** means the scoped behavior is supported by source or offline
evidence. **Approved deviation** cites a specific owner decision. **Open**
means an active functional or release-delivery item remains. A registered
difference can coexist with an Open item stated on the same row.
Connection, transport, drivers and OS integration may differ under #389.
A build switch or pending native check is identified separately.
The [original follow-up drafts](archive/plans/original-parity-follow-ups.md) preserve
the baseline findings. Current tracking is below.

Messages are host-side MIDI. PC means Program Change, CC means Control
Change, PODxt commands are shown with the `03` product prefix, and Variax
commands are shown without the bridge envelope. **Local** means zero device
messages. A separate file load, live audition or Sync can cause its own
traffic. For Rust, `podxt::` and `variax::` refer to the device crate in
protocol chains. Editor types and method names refer to
[`src/families`](../src/families/) and [the shared shell](../src/app/shell/).
[The PODxt parameter table](podxt-live-parameter-table.md),
[control matrix](podxt-live-control-matrix.md), and
[Variax transaction record](variax-write-transactions.md) give the per-control
wire inventory behind the grouped editor rows.

## Approved deviations from the originals

[#424](https://github.com/guirossibrum/VariaxWorkbench/issues/424) retired the
[#422](https://github.com/guirossibrum/VariaxWorkbench/issues/422) macOS
software-wide rounding deviation for owner USB packages. Both owner USB
packages use the [pinned profile](math-profiles.md#owner-package-and-editor-profile-policy).
Build switches control stored writes.

| Date | Issue | Original behaviour | Workbench behaviour | Reason | When to revisit |
| --- | --- | --- | --- | --- | --- |
| 2026-11-30 | [#459](https://github.com/guirossibrum/VariaxWorkbench/issues/459) | Workbench 1.75 regenerates the image in `L6VariaxMIDITranscoder.EncodeParamChange` and sends the metadata difference for a shift while Alternate tuning is off. | Tuning values and presets are edited locally while Alternate tuning is off. The Enable control still sends the full program, and stored writes include the tuning values. | The owner made Enable a gate after disabled tuning edits caused brief audio dropouts. | Hardware acceptance under #459. |
| 2026-11-30 | [#448](https://github.com/guirossibrum/VariaxWorkbench/issues/448) | Static inspection found no Undo commands or menu entries in Workbench 1.75 or Line 6 Edit 3.06. | The Edit menu offers multi-step Undo, Redo and Revert to original. Live restores send through the existing Variax or PODxt working-buffer path before publishing the result locally. PODxt uses the direct controller encoder for changed values, including the normal merge for model changes. | The owner approved local edit history and live restoration using existing messages. | Owner Linux acceptance after both editor families adopt the shared history. |
| 2026-11-30 | [#443](https://github.com/guirossibrum/VariaxWorkbench/issues/443) | The legacy editors use their original platform connection and shutdown paths. | Linux shows failed PODxt startup identity before checked ALSA close, bounds its close wait to two seconds, and relinquishes the rig lease on Quit. The card offers identity retry after silence or lock contention. macOS retries a missing passive registry iterator once. | Keep startup and Quit responsive through a native connection stall. | Native hardware evidence and future changes to ALSA teardown or passive macOS inventory. |
| 2026-11-29 | [#426](https://github.com/guirossibrum/VariaxWorkbench/issues/426) · [#405](https://github.com/guirossibrum/VariaxWorkbench/issues/405) | Workbench 1.75 sends live working-buffer edits without making a library backup. | Live and working-buffer sends follow the original backup behavior. Stored writes, including Write to device, Sync, Store and bank writes, require verified G5 backup evidence. | The owner removed the live-edit backup prerequisite and retained G5 admission for stored writes. | Changes to stored-write admission or the approved restore procedure. |
| 2026-11-29 | [#410 decision 5](https://github.com/guirossibrum/VariaxWorkbench/issues/410) · [#412](https://github.com/guirossibrum/VariaxWorkbench/issues/412) | Both originals call `L6EditorApp.MaybeShowHelpOnStartup` and default to opening Help. First runs and version changes force the popup. | Help opens only on request. Help and General preferences drop the startup checkbox. CLI schema 1 keeps a read-only legacy value for existing readers. | The owner chose manual Help across the bundled editors. | Changes to startup, Help, or preferences. See [original editor preferences](original-editor-preferences.md). |
| 2026-11-29 | [#410](https://github.com/guirossibrum/VariaxWorkbench/issues/410) · [#412](https://github.com/guirossibrum/VariaxWorkbench/issues/412) | Line 6 Edit's `L6Librarian.GetPatchTreeItemRenderInfo` marks modified channels with an icon. | A PODxt channel retains its draft marker, status and brief action hint. The detailed saved-slot comparison is available through the CLI. | Keep the channel help focused on available actions. | Changes to channel rows or saved-slot comparison. |
| 2026-11-29 | [#410, decision 5](https://github.com/guirossibrum/VariaxWorkbench/issues/410) · [#411](https://github.com/guirossibrum/VariaxWorkbench/issues/411) | Workbench 1.75 signals a modified position with an icon and hover text. Line 6 Edit 3.06 reports modified tones and offers Exit or Cancel for unsynchronized device changes. Original file AskSave uses Yes, No and Cancel. | The bundled editors share “Unsaved” for local document changes and “Modified · not stored on device” for an open model or tone that differs from its device slot. Their close and Quit prompts use Save, Keep editing and Discard. Only existing family save actions enable Save. The file transition and rename prompts keep their original choices. | Give both editors the same wording and close controls while preserving each family's save behavior. | Changes to dirty status, device-slot comparison, or the shared close prompt. Recheck at the release 1.0 parity review. |
| 2026-11-29 | [#401](https://github.com/guirossibrum/VariaxWorkbench/issues/401#issuecomment-7258183166) | After Yes in `L6Editor.AskSave`, `L6EditorApp.OnEditorSaveChangesToCurrentPatch` reports an I/O error and returns success for a file-backed patch. The caller continues switching, closing or quitting. | A failed write aborts the requested action, keeps the draft visible and dirty, and says the changes were not saved. | Preserve the user's edits when publication fails. | Changes to AskSave, save, close, Quit, patch switching, or the rename prompt. Recheck at the release 1.0 parity review. |
| 2026-11-25, reaffirmed 2026-11-29 | [#241](https://github.com/guirossibrum/VariaxWorkbench/issues/241) · [#401](https://github.com/guirossibrum/VariaxWorkbench/issues/401#issuecomment-7258183166) | `L6IFFUtils.SaveFile` deletes the target and writes directly. A failed write can leave the original missing, empty or partial, including on explicit Save and bundle Save. | File saves write a temporary sibling and publish only after the write completes. An eligible opened or created file may be replaced by Save. Save As and new copies use non-overwriting publication. | Preserve the old contents through write failure and prevent unintended replacement. | Changes to file writers, Save or Save As destinations, bundle saves, or platform-specific publication. Recheck at the release 1.0 parity review. |
| 2026-11-29 | [#389](https://github.com/guirossibrum/VariaxWorkbench/issues/389) · [#405](https://github.com/guirossibrum/VariaxWorkbench/issues/405) | `L6MIDIManager.SendPC` and `L6PatchManager.SendEditBuffer` use the original connection and MIDI implementation. `L6EditorApp.Shutdown` releases the original editor connection. | Native transport and connection handling may use the rig lease, identity checks, and checked release. The editor action still follows the original operation order and message scope. | Support current native OS routes and preserve exclusive access and checked release for the supported rig. | A new transport or platform, a change to identity, release, or lease handling, or a change that could alter editor message scope or order. |
| 2026-11-29 | [#418](https://github.com/guirossibrum/VariaxWorkbench/issues/418) · [#410 owner decision](https://github.com/guirossibrum/VariaxWorkbench/issues/410#owner-decisions-2026-11-29) | Line 6 Edit keeps the MIDI port open. Workbench enables Variax MIDI on connection and uses that connection for Follow and editor sends. | Linux uses a held ordered ALSA receiver for PODxt and a claimed USB interface 1 for Variax. macOS holds USB interfaces 0 and 1. Identify when arming the native route and perform checked release on teardown or foreground handoff. | Preserve the original editor timing while keeping attachment validation and native release under the rig lease. | Changes to native claims, identity, Follow, tuner ownership, or editor close and handoff. |
| 2026-11-29 | [#438](https://github.com/guirossibrum/VariaxWorkbench/issues/438) (P02) | Line 6 Edit 3.06 `L6SharcTonePatchManager.OnSysex` accepts nine-byte save notices. It waits 2.5 seconds and calls `RequestDevicePatch` for the saved name, except for Amp Setups (wire `0x02`). | The owner enabled `NOTIFICATION_READS_APPROVED`. The editor follows that save sequence through the checked ordered or held receiver. The same switch enables the existing Tap, model and FX-recall notification reads. | Restore Line 6 Edit notification-read parity on the verified native route. | Validate on the owner rig under [#390](https://github.com/guirossibrum/VariaxWorkbench/issues/390). |
| 2026-11-29 | [#404](https://github.com/guirossibrum/VariaxWorkbench/issues/404#issuecomment-7258408527) | `L6EditorApp.ShowToneTransfer`, `UploadCurrentTone`, and `LoadPatchFromURL` provide CustomTone access. `L6EditorApp.OnAction` provides the software-update link and calls `RunL6Monkey`. | Release 1.0 omits CustomTone integration, the software-update link, and the Line 6 Monkey launcher. Compatible local tone files and bundles still open. | Line 6's legacy services are unavailable, and firmware updates are outside the approved scope. | Revisit only if the owner reopens online services or firmware work. |
| 2026-11-29 | [#403](https://github.com/guirossibrum/VariaxWorkbench/issues/403#issuecomment-7258399638) · [#407](https://github.com/guirossibrum/VariaxWorkbench/issues/407) | `L6EditorApp.ShowHelp` opens the original help for its own layout and controls. | Workbench writes its own help text following the original structure and topics. Source-recorded original pictures are marked placeholders in one replaceable source until Workbench screenshots replace them. | Workbench's layout differs, so its instructions describe the current interface. | Replace the placeholders when the app design is complete under #407. |
| 2026-11-29 | [#399](https://github.com/guirossibrum/VariaxWorkbench/issues/399#issuecomment-7258478169) | `L6PatchManager.RefreshBundle` bypasses DSP via `BeginPatchBlockGet` and restores it through `EndPatchBlockGet` on normal completion. Stopping within a bank throws `NullPointerException`. A stop at a bank boundary and errors that leave the device open can leave DSP bypassed. On a MIDI timeout, `L6EditorApp.HandleAppException` closes the device and `L6VariaxDevice.OnClose` attempts to restore DSP. | When releasing the guitar after any stopped or failed Refresh, send DSP on (`4C 00`) while the connection is open. A stop within a bank ends cleanly. At a bank boundary, keep the original last name-matched PC or PC 55 fallback, followed by the working-buffer resend. | Restore DSP before returning the connection and handle cancellation without a crash. | Changes to Refresh, Sync, store, cancellation or connection release, and the release 1.0 parity review. |
| 2026-11-29 | [#434](https://github.com/guirossibrum/VariaxWorkbench/issues/434) | Workbench 1.75 checks for stop between patches in `L6VariaxPatchManager.RequestDeviceBank` and `SendDeviceBank`. `RequestDevicePatch` waits for each requested `0x3C` span. `SendDevicePatch` uploads the working buffer, waits 100 ms, sends one `0x61`, and calls `WaitForAck` once for an eight-byte `0x71` reply. | Check the existing stop flag inside span and store reply waits at the host poll boundary. A cancelled span exits before the next request. A cancelled store that reached the acknowledgement wait leaves the slot state unknown and stops Sync. The normal commands, timing and reply filters are preserved. | Let an active worker return promptly when the user stops or closes the task. | Changes to read or store cancellation, checked release, or the release 1.0 parity review. |
| 2026-11-28 | [#314](https://github.com/guirossibrum/VariaxWorkbench/issues/314) (P05) | `L6SharcToneEditor.ShowTuner` opens a single Line 6 Edit tuner dialog through `L6TunerDisplay._Show`. | Workbench keeps Digital and Analog views in one tuner window. Both use the same tuner readings, and changing views leaves device-mode behaviour alone. | Offer the two owner-approved presentations over the existing tuner session. | Revisit if the tuner UI or device-mode behaviour changes. |
| 2026-11-29 | [#415](https://github.com/guirossibrum/VariaxWorkbench/issues/415) · [#410](https://github.com/guirossibrum/VariaxWorkbench/issues/410) | Workbench 1.75 displays the guitar body at a fixed art size beside its controls and keeps the tuning block fully visible. | The guitar photo fits the remaining space up to its native art size, with the inspector alongside and a full-width tuning card below. The card uses tighter string rows in shorter workspaces and scrolls when needed. | Keep the editor usable across the supported window sizes and pixel densities. | Recheck when Variax workspace geometry, toolbar height, or tuning card content changes. |
| 2026-11-29 | [#410](https://github.com/guirossibrum/VariaxWorkbench/issues/410) · [#413](https://github.com/guirossibrum/VariaxWorkbench/issues/413) (P05) | Line 6 Edit offers Tuner from the toolbar and Editor menu and sends CC 69 on before showing the dialog. Hide dismisses the dialog and sends CC 69 off. | Workbench offers the toolbar button with Ctrl/Command+T and shows startup progress during the worker exchange. One X or Escape dismisses after successful off. A failed off keeps the error visible. | The owner requested one toolbar entry and dismissal after a successful stop. | Revisit when #418 integrates held connections or the tuner open and stop workflow changes. |
| 2026-11-29 | [#414](https://github.com/guirossibrum/VariaxWorkbench/issues/414) · [#410 owner decisions](https://github.com/guirossibrum/VariaxWorkbench/issues/410#owner-decisions-2026-11-29) | Line 6 Edit offers targeted Get and Save Amp Setup on the connected PODxt and offers Paste Swap Buffer even before a copy. | File actions dims targeted Get and Save Amp Setup while their #395 admission switches are closed. Paste Swap Buffer is dimmed when empty. The same shared menu control identifies Send and Save FX Setup as Tone Locker staging. | Show command availability and its reason before the user starts an action. | Review Get and Save Amp Setup when the #395 tests release their switches. |
| 2026-11-29 | [#410 decisions 1 and 5](https://github.com/guirossibrum/VariaxWorkbench/issues/410) · [#416](https://github.com/guirossibrum/VariaxWorkbench/issues/416) | Each original editor sends gestures to its own device working buffer while connected. Workbench 1.75 can also replay a local draft when the guitar selector lands on its slot. | Workbench shares working-buffer dispatch across the bundled device editors. Owner-build switches admit direct PODxt edits, gestures with the Variax Live editing toggle enabled, and explicit preset selection. Physical Follow selects locally while draft replay awaits its separate test. | The owner approved cohesive behavior across the bundled editors and limited the next rig run to those three send paths. | Review the hardware evidence for physical draft replay and at the 1.0 parity review. |

## Channel and preset selection

**Match — visible ordering in the originals and the #386/#388 target.**
Both originals handle the click on the Swing event thread. Inside
`L6Editor.SetCurrentPatch`, `OnPatchSwitched`, `OnEditorPatchSwitched`
and `SetEditMode` update widget state. `L6Panel.RepaintNow` is empty.
`L6MIDIManager.SendPC` → `_SendPC` → the native `SendPC` runs
synchronously in that handler. Unsynchronized edit-buffer sends also
run in the handler, including the PODxt branch through
`L6SharcToneEditor.OnPatchSwitched` → `SendEditBuffer`. Swing paints the selected channel or preset after the
handler returns. Variax alone paints a loading icon early via
`L6VariaxEditor.OnBeginLoadingPatch` → `ShowLoading`. The new preset
display follows the send. Sound first, screen second is the reference behavior.
[Corrected flow trace](https://github.com/guirossibrum/VariaxWorkbench/issues/386#issuecomment-7257244277)

### P01. PODxt librarian and physical channel selection

1. **Original click.** `L6Librarian.actionPerformed` / `OnEditObject` → `OpenPatch` →
   `L6EditorApp.OnLoadDevicePatch` → `L6Editor.SetCurrentPatch`. Suspend
   MIDI dispatch, run `AskSave`, select the local patch and update widget
   state. Then
   `L6PatchManager.SendEditBufferOrPC` →
   `L6SharcTonePatchManager.ChangeDeviceProgram` sends one `C0 nn` for a
   synchronized tone. An unsynchronized copy uses `SendDeviceEditBuffer`
   (`03 74 0A` and its temporary tone) without a store. Swing paints the
   selection after the handler. A clean click has no read-back, retry, or
   Cancel selection. Cancellation in the original
   selection flow can restore the current buffer via `SendEditBuffer`.
2. **Original footswitch.** `L6SharcTonePatchManager.OnPC` →
   `NotifyListenersOfPatchChange` → `L6Editor.OnMIDIPatchChange` →
   `SetCurrentPatch` with outgoing PC suppressed. A local unsynchronized
   destination can still be re-sent.
3. **Rust click.** `LivePanel::recall` processes accepted requests FIFO.
   Each click sends one Program Change, then publishes the local saved tone.
   A missing copy gets one addressed read after the send. Send failure
   keeps the previous display. The local unsynchronized app copy stays in
   its draft while the replay switch is closed.
4. **Rust footswitch.** The #390 Follow path selects a clean local tone
   without an outgoing PC or buffer read. Unsynchronized replay remains
   behind `AUTOMATIC_DRAFT_REPLAY_APPROVED`.
5. **Match.** The release 1.0 click matches the one-shot send and local-copy
   order. Native verification remains on [#386](https://github.com/guirossibrum/VariaxWorkbench/issues/386).
   [Owner decision](https://github.com/guirossibrum/VariaxWorkbench/issues/386#issuecomment-7259032028) ·
   [Channel switch audit](podxt-channel-switch-audit.md) ·
   [Post-1.0 outgoing-tweak protection](https://github.com/guirossibrum/VariaxWorkbench/issues/409).

### V01. Variax editor preset buttons and physical knob selection

1. **Original click.** `L6VariaxEditor.actionPerformed` (`kSELECT_POSITION_n`) →
   `L6Editor.SetCurrentPatch` → local selection/widget state →
   `L6PatchManager.SendEditBufferOrPC`. A synchronized slot uses
   `L6VariaxPatchManager.ChangeDeviceProgram` (one PC) and a local draft
   uses `SendDeviceEditBuffer` (`0x43`). Both branches audition without
   a store or read-back. Swing paints the new selection after the send.
2. **Original knob.** `L6VariaxPatchManager.OnPC` →
   `PCFilterThread.OnPC` → `DoPC` → `L6Editor.OnMIDIPatchChange`.
   Restart the timer on each PC (300 ms synchronized, 1,000 ms
   unsynchronized). `_OnCC` suppresses controllers within 250 ms of the
   last PC. `SetCurrentPatch` runs AskSave for a dirty standalone patch.
   Save or Discard continues to the destination. Cancel sends the retained
   working buffer. For an unsynchronized destination the shared
   `L6PatchManager` sends the edited copy without echoing the PC.
3. **Rust click.** `select_library_position` → `live_select_explicit` queues
   a synchronized slot for a single PC before publication, with failure
   keeping the prior selection. The dirty-slot route sends one 0x43.
   Separate select and audition switches control admission. Offline or
   locked paths can change the local selection without a device send.
4. **Rust knob.** `decode_follow_event` → `Snapshot::receive` settles
   synchronized/dirty slots at 300 ms/1 s and filters controllers for
   250 ms. The clean path selects locally; the admitted dirty path sends
   one 0x43 on the held Follow session before publication. Save and Discard
   continue to the dirty slot. Cancel sends one 0x43 for the retained model.
   The CLI can replay a draft on the same checked session.
5. **Match** for the #388 and #398 selection order and Follow filters
   and the #469 draft replay transcripts offline. Native acceptance
   remains pending. [#469](https://github.com/guirossibrum/VariaxWorkbench/issues/469)

## PODxt Live actions

| ID and action | Line 6 Edit 3.06 and messages | Workbench at reviewed master and messages | Finding |
| --- | --- | --- | --- |
| P02. Follow knob, pedal, Tap, tuner, clip, FX recall and device Save | `L6SharcTonePatchManager.OnCC` → `L6SharcToneMIDITranscoder.DecodeCCParamChange` → `L6Editor.OnMIDIParamChange` updates local values. CC 64 is Tap, CC 69 > 63 is tuner on, CC 19 → `L6SharcToneEditor.OnFXSetup` → `MergeEditBuffer` reads `03 75`. `OnSysex` decodes wrapped CC and clip; save notice leads to `RequestDevicePatch` (`03 73` → `03 74`), then `OnMIDISave` refreshes and synchronizes the local copy. | `LivePanel::poll_follow` follows a clean physical PC from the local library without echo or a buffer read. The notification worker reads the working buffer once for Tap, FX recall and the original model-change notifications (Cab stays local). It reads the addressed Tone or FX after the original 2.5 s save settle, and handles Amp saves locally. Controller, Tweak, tuner-mode and clip notices update local state. | **Match** for the scripted #390 sequences. The owner enabled notification reads in #438. Automatic dirty-tone replay still awaits its separate first test. Native acceptance remains in [#390](https://github.com/guirossibrum/VariaxWorkbench/issues/390) and [#386](https://github.com/guirossibrum/VariaxWorkbench/issues/386). |
| P03. Amp, cab, mic, room, gate, compressor, EQ, Stomp, Mod, Delay, Reverb, Wah, Volume, block enables and position, NOTE, Tweak/pedal assignment, metadata | `L6Editor.OnControlChange` → `L6SharcToneEditor.OnParamChange` / `OnEQBandDragged` → `L6Editor.HandleParamChange` → `L6PatchManager.ChangeParam` → `L6SharcTonePatchManager.SendDeviceParamChange` → `L6SharcToneMIDITranscoder.EncodeParamChange`. Single CC, paired CC or SysEx by parameter. Amp model uses CC 12, with the Load Amp Defaults setting reflected in its mode; mic CC 70; Tweak CC 108; Mod speed and delay time have separate high/low values. Model pack, descriptor and NOTE changes update dependent controls. The Amp/Comp switch and DI toggle also dispatch here. Librarian metadata changes are local until transfer. | The ordinary Stage routes samples through `direct_edit` and the shared direct encoder; the projected model and dependent controls are updated by the gesture path. Amp selection carries Load Amp Defaults. The table selects cab-specific mic labels while preserving CC 70 ordinals and builds Tweak choices from the active layout. Tap updates tempo/NOTE and EQ reset dispatches directly. Checked stage/Apply and Undo belong to the explicit diagnostic workflow. | **Match** for the mapped direct gestures and offline message evidence. Native direct editing and firmware-dependent companion defaults across the full catalogue remain unverified under [#391](https://github.com/guirossibrum/VariaxWorkbench/issues/391). [Parameter evidence](podxt-live-parameter-table.md) |
| P04. Linked Variax family/model and associated controls | `L6SharcToneEditor.SetupBottomPanel` → `SetCurrentVariaxFamily` / `UpdateVariaxPanel` selects the local panel. Electric Model and Tone follow `OnParamChange` → `L6SharcToneMIDITranscoder.EncodeParamChange` / `WrapVariaxMessage` as CC 120 and 121. Ordinary PODxt PC can recall a saved link. | The Stage and CLI select the original four panels locally. The electric controls change the playing buffer with one wrapped message per changed value through the #392 build switch. The file layout retains the stored family. Checked `LivePanel::recall` sends the PODxt PC to recall saved links. | **Match** on fake transport for the electric editor messages and picker scope. Physical Model and Tone behavior is untested on hardware. Acoustic and Bass have local panels and file controls. [#392 evidence](podxt-linked-variax-test-card.md) |
| P05. Tap and tuner | `L6SharcToneEditor.Tap` updates tempo and NOTE controls. `ShowTuner` / `HideTuner` → `L6TunerDisplay.SetTunerMode` → `L6SharcToneDevice.SetTunerMode` sends CC 69. `UpdateTuner` queries globals 22/23 (03 57 / 03 56). | The Stage uses the direct Tap/tempo path. `LivePanel::tuner_command` → `queue_read(Tuner)` shares the 100 ms per-query silence wait, 248 ms post-pair interval, manual mode control and physical-off no-echo branch with the CLI worker. The ordered editor receiver sends CC 69 first on its verified session. Routes awaiting #418 still use the owned-link setup. Device-on auto-open remains closed. | **Approved deviation** for the Digital and Analog views (#314) and toolbar and stop presentation (#413). Fake transports verify the held-session traffic. Native acceptance remains pending. [#314](https://github.com/guirossibrum/VariaxWorkbench/issues/314) · [Tuner trace](#podxt-live-tuner-314) |
| P06. Send, Get, Merge and Swap edit buffer | `L6EditorApp.OnAction` → `L6Editor.SendEditBuffer` → `L6SharcTonePatchManager.SendDeviceEditBuffer`: `03 74 0A` with 160-byte tone. Get → `L6PatchManager.RequestEditBuffer` → `RequestDeviceEditBuffer` (`03 75` / `03 74`) and selects the response. `MergeEditBuffer` imports selected model data; Swap uses `CopyCurrentPatchToSwapPatch`, `CopySwapPatchToCurrentPatch` and `SwapCurrentPatch`. Copy to swap is local; applying it uses the editor's edit-buffer send path. | `PodxtEditor::begin_edit_buffer` → `LivePanel::start_patch` uses the shared editor exchange. Get sends one 03 75, then prompts before adopting and sends 03 74 for the adopted or retained buffer. Merge imports selected model words locally. Copy to Swap is local; applying or exchanging Swap and manual Send use one 03 74 0A. The ordinary exchange omits the #222 verification reads. | **Match** for the #393 Get, Merge, Send and Swap paths on fake transport. Hardware verification is tracked in [#393](https://github.com/guirossibrum/VariaxWorkbench/issues/393). File transitions and current-patch clipboard actions remain in S04/S08. |
| P07. Save current patch, Write selected/Sync, Revert, save/discard choices | `L6Librarian.actionPerformed` → `L6EditorApp.SyncDevice` → `L6PatchManager.Synchronize_Write` / `Synchronize_Read`. Flagged or modified items are processed in topology order. Writes send one `03 71` per slot and one `03 72` for the block, then wait for `03 50`/ `03 51`. Revert reads selected slots using `03 73`/ `03 74`. The shipped Sync dialog shows the modified-item checklist. | The Locker and its CLI use the one-block editor worker and addressed revert. Get Bundle and Save selected export from the staged image. Backup Device reads a separate bundle. The verified backup is admitted locally. Whole-bundle replacement routes the playing patch through the closed audition path before offering this Sync action. | **Match** for the offline message sequences, selected/all targets and current-patch reselection verified in #394. Store switches remain closed. [Store evidence](podxt-store-test-card.md) · [Locker evidence](podxt-tone-locker-test-card.md) |
| P08. Targeted Get and Send, Save Amp and FX setups, and Librarian setup apply | `L6SharcToneEditor.GetSendCurrentPatch`, `SaveAsAmpSetup`, `SaveAsFXSetup` and `OnSetCurrentPatch`. Targeted Get and Send use Tone slots. Amp save can commit immediately after confirmation. FX save stages for Sync. The Librarian applies the selected setup parameters to the working buffer. | The GUI and CLI share the transfer planners and use the same gated workers. Librarian partial apply keeps the current patch and uploads one working-buffer frame. | **Match** for the offline subsets, staging and send sequences verified in #395 and #406. Menu availability differs under [#414](#approved-deviations-from-the-originals) with hardware verification pending. [Targeted transfers](#podxt-targeted-patch-transfers-and-setup-saves-395) · [Librarian setup apply](#podxt-librarian-setup-apply-and-device-image-406) |
| P09. Randomize, Mutate and EQ reset | `L6SharcToneEditor.OnAction` → `L6Editor.RandomizeCurrentPatch` or per-value mutation → `SendEditBuffer` when connected; `03 74` for a whole send. EQ resets use `SetDisplayedParam` and `UpdateEQ` with the parameter path. | Stage EQ reset calls the direct live ResetLiveEq path or resets the offline tone immediately. The shipped 3.06 menu flag for Randomize/Mutate is false on Windows and macOS. Master has no corresponding menu. | **Match** for the exposed EQ reset. Randomize and Mutate are post-1.0 candidates under [#396](https://github.com/guirossibrum/VariaxWorkbench/issues/396). |
| P10. Startup, Refresh, Get one item and Get bundle | `L6PODxtDevice.OnInit` → `UpdateInstalledPacks`. `L6EditorApp.RefreshDevice` → `L6PatchManager.RefreshBundle` → `L6SharcTonePatchManager.RequestDeviceBank` / `RequestPatch`. PODxt Live has 128 tones, 107 amp setups and 64 FX setups. On the first refresh after configuration, `L6SharcToneEditor.OnPostRefresh` queries the program and edited state and imports model data from `RequestEditBuffer` only if edited. `L6PatchManager.RequestBundle` requests all banks with no post-refresh probes. | [#397](https://github.com/guirossibrum/VariaxWorkbench/issues/397) routes initial and manual Refresh through `LivePanel` → `podxt::read_live_tracking_reply`. The pack probe precedes the 299 addressed reads. The first refresh queries 17, then 28 if the program reply identifies a channel. A missing edited-state reply selects the saved tone. Only a reported edit requests the working buffer and creates an unsynchronized copy while keeping the addressed image. Locker Backup Device reads the addressed bundle without those probes. Get Bundle saves the local image. | **Match** in the scripted refresh, selection and import sequences. (a) Attachment, framing, ownership, checked release and late-reply isolation. (b) #310 session reuse and presentation, #384 linked-guitar sequencing and #306 bounded same-address silence recovery. Native verification is pending on the [test card](podxt-live-reads-test-card.md#397-initial-and-manual-refresh). |

## Variax 300/600 actions

| ID and action | Variax Workbench 1.75 and messages | Workbench at reviewed master and messages | Finding |
| --- | --- | --- | --- |
| V02. Follow preset and physical knobs, show clip and overload notices | `L6VariaxPatchManager.OnPC`, `_OnCC` and `OnSysex` filter selector and controller input. `L6VariaxMIDITranscoder.DecodeCCParamChange` maps CC 79 to tone and CC 84 to `L6VariaxDevice.HandleTuningOverride`. `L6VariaxEditor.OnParamChange` and `IsSyncClearedByParamChange` apply MIDI tone only when the preset saves it. `OnClipIndicator` gives a 200 ms pulse and `OnDSPOverload` opens an alert. `L6VariaxDevice.HandleMIDIQueueOverflow` logs to diagnostics. | `Snapshot::receive` and `follow_tone_position` show observed values and apply saved tone without echoing CC 79. Clip has its own 200 ms indicator, DSP overload is acknowledged once, and overflow is diagnostic. The observed CC 7 volume and read-only CC 84 label follow the #275 scope. | **Match** for the ordinary status and saved-tone behavior offline (#400). #398 covers dirty-slot replay and preserves the V01 settle windows. Native acceptance and physical notice coverage remain under [#275](https://github.com/guirossibrum/VariaxWorkbench/issues/275). |
| V03. Body and pickup selectors, pickup position/angle/level/wiring, pot/cap/taper, tone position, tuning enable and offsets, twelve-string shift/detune/mix/link/reset | `L6VariaxEditor.OnParamChange`, `ShiftTuning`, `SetAllStringShift` / `SetAllStringDetune` / `SetAllStringMix` → `L6Editor.HandleParamChange` → `L6VariaxPatchManager.SendDeviceParamChange` → `L6VariaxMIDITranscoder.EncodeParamChange`. Tone knob position uses CC 79. Other model edits generate `0x3B` differences or `0x43` full loads. Alternate-tuning transitions can send a muted difference then an unmuted full program. The original does not wait for the diff acknowledgement or read the program back. | The typed controls submit immediately and coalesce adjacent pending samples from the same drag (#430). Tone position emits CC 79. Program edits use `0x3B`, tuning transitions use the muted difference followed by `0x43`, and whole-model auditions use `0x43`. The editor uses the same send-only family procedures as the CLI. | **Match** for the offline program-message sequences and Follow filters (#398). (a) The editor serializes sends on the held connection. Bridge setup and checked release occur at connection boundaries. The ordinary live switch follows #410 decision 1. Physical draft replay is tracked separately. [Control inventory](#variax-live-control-dispatch-398) |
| V04. Send / Get edit buffer | `L6EditorApp.OnAction` → `L6Editor.SendEditBuffer` → `L6VariaxPatchManager.SendDeviceEditBuffer` → `EncodePatch`: one `0x43`. Get calls `L6PatchManager.RequestEditBuffer` → `RequestDeviceEditBuffer` → `RequestDevicePatch` with no destination: two 32-word `0x3C` requests at 851 and 883 (2.5 s per wait) and loads returned settings. | Manual Send uses `EditorDevice::send` and one 0x43. Get uses `EditorDevice::get` and two metadata requests. The #399 adoption path reads before the prompt, then auditions the adopted or retained buffer when admitted. CLI separates capturing the read from adopting it. | **Match** for the offline exchange and post-read adoption. Manual Send and Get playback are enabled under [#460](https://github.com/guirossibrum/VariaxWorkbench/issues/460). Hardware verification remains in [#398](https://github.com/guirossibrum/VariaxWorkbench/issues/398)/[#399](https://github.com/guirossibrum/VariaxWorkbench/issues/399). File lifecycle prompts are tracked in S08. |
| V05. Write selected, Sync modified, Read unmodified selected and Revert | `L6Librarian.actionPerformed` → `L6EditorApp.SyncDevice` → `L6PatchManager.Synchronize_Write`/ `Synchronize_Read`. Single/flagged or modified targets follow the same iterator. The family block uses `0x4C 01/00`; write uses `SendDevicePatch`: `0x43`, 100 ms, `0x61` at flash index, one wait for `0x71`. Revert uses `RequestDevicePatch`: PC then two metadata `0x3C` requests. `OnPostDeviceTask` can send PC or the unsynchronized buffer on completion. | `VariaxEditor::sync_dialog` lists modified rows independently. The shared `sync_with_playback` uses one DSP block, PC plus two metadata requests for a model read, and the ACK-only model store. A completed write reselects the current positioned model, then runs post-task playback. A clean stop reselects but skips post-task playback. An error skips both; checked release restores DSP if End was skipped. | **Match** for normal Sync, Read unmodified and Write sequences offline. The macOS editor runs the same DSP block and batch over its held bridge session ([#436](https://github.com/guirossibrum/VariaxWorkbench/issues/436)). Native store and playback remain in [#205](https://github.com/guirossibrum/VariaxWorkbench/issues/205). Exceptional DSP cleanup is recorded with V07 and [#399](https://github.com/guirossibrum/VariaxWorkbench/issues/399). |
| V06. Rename bank, write bank name, revert bank name | `L6PatchTree.RenameSelected` → `ValidateRename` flags the name independently. `L6PatchManager.Synchronize` processes bank attributes before models. `L6VariaxPatchManager.SendBankName`: PC to first position, 200 ms, `0x6C` + 18 ASCII bytes, 700 ms, no ACK. `RequestBankName`: PC, 200 ms, `0x6D` request/reply. | A bank rename has its own pending marker and Sync row. Selected or batch revert addresses the bank with PC, waits 200 ms and requests `0x6D` before processing that bank’s selected models. File save and close use document persistence. The original `0x6C` sequence is enabled by #461. | **Match** for independent selection, ordering, read sequence and close/save behavior offline. Hardware acceptance of the enabled store remains pending in [#461](https://github.com/guirossibrum/VariaxWorkbench/issues/461). [Device acceptance requirements](../src/families/variax/editor/bank-name-sync-design.md#device-acceptance-boundary) |
| V07. Startup / Refresh / Save Backup Bundle | `L6EditorApp.RefreshDevice` / `BackupDevice` → `L6PatchManager.RefreshBundle` / `RequestBundle` → `L6VariaxPatchManager.RequestDeviceBank` → preset PC + two `0x3C` blocks each, one `0x6D` after the fifth slot for each of 12 names, bulk DSP handling on Refresh, and post-task `SendEditBufferOrPC` where called. Save writes the result to a bundle file. | Refresh and Save Backup Bundle use the #399 editor-library transfer, with two metadata reads per slot and one name request per bank. Refresh brackets the read with DSP bypass/enable and handles the two playback steps; backup reads with DSP active and writes a native .vwb before playback. Startup uploads the starting working model at normal completion and again in post-task playback. Only a bank-boundary stop sends the name-matched Program Change (PC 55 when no name matches), then restores the buffer. The standalone checked download fallback still verifies return. G5 full-program backup is separate. | **Approved deviation** for DSP restoration at checked release after abnormal Refresh and clean termination of a mid-bank stop. The [approved-deviations register](#approved-deviations-from-the-originals) covers the [#399 decision](https://github.com/guirossibrum/VariaxWorkbench/issues/399#issuecomment-7258478169). Save Backup Bundle is enabled under [#460](https://github.com/guirossibrum/VariaxWorkbench/issues/460) and awaits hardware verification. Refresh playback is enabled under [#463](https://github.com/guirossibrum/VariaxWorkbench/issues/463). Startup scheduling and checked release follow [#384](https://github.com/guirossibrum/VariaxWorkbench/issues/384)/[#310](https://github.com/guirossibrum/VariaxWorkbench/issues/310), with startup playback and publication tracked in [#421](https://github.com/guirossibrum/VariaxWorkbench/issues/421). [Task evidence](#variax-librarian-task-evidence-399) |
| V08. String Volume Setup, sliders, OK and Cancel | `L6VariaxStringVolumeDialog.Show` → `L6VariaxDevice.GetStringVolumes` (`0x57`). `StringVolSlider.stateChanged` → `SendVolumes` → `SetStringVolumes` (`0x54`), including changes during initialization. Cancel re-encodes the original fractions. OK calls `WriteStringVolumes` (`0x56`). The Piezo branch calls `SetDSPEnabled` (`0x4C`) from a checkbox omitted from both shipped layouts. | GUI and CLI use `string_levels::with_editor_dialog` with one initial read, ordered six-word updates, and one Cancel restore or OK store before checked release. RAM test evidence uses `with_temporary_edit`. | **Match** for the exposed actions on fake transports. Hardware and flash-persistence verification remain pending. Hidden Piezo is post-1.0. [String-level API](variax-string-levels.md) |
| V09. Managed tuning presets and Pickup Presets | `L6VariaxEditor.ShowTuningPresetDialog`, `LoadTuningPresets` and `SaveTuningPresets` manage tunings. `ShowPickupPresetDialog` and `PickupPresetDialog.OnAction` offer the selected body's Bridge, Middle and Neck positions when present. Pickup 1 starts at the first choice and pickup 2 at the last. OK sets the bounded angle first, then sets the bounded position and sends the combined live edit when connected. Cancel makes no edit. | `tuning_presets_dialog` keeps managed tunings and #241's tuning-off presentation. `open_pickup_positions` and `Position::apply` implement the body presets for desktop and CLI. Local placement changes the selected pickup's position and angle together. Live audition uses the automatic edit path. | **Match** for the exposed pickup presets and local tuning intent. Named pickup-setup persistence was unreachable in the shipped editor. [#400](https://github.com/guirossibrum/VariaxWorkbench/issues/400) · [#241](https://github.com/guirossibrum/VariaxWorkbench/issues/241) |
| V10. Reload coefficient definitions and DSP diagnostics | `L6VariaxEditor.OnAction` has an unbound definition-reload branch. `OnDSPUsageUpdate` needs a meter that `OnInit` only constructs under a disabled flag. `OnTuningOverride` calls `UpdateTuningPanel`, which uses override to disable editing only for Tyler. | Ordinary clip and overload match V02. The owner-requested #275 read-only tuning status remains. | **Match** for release scope. Definition reload and the DSP meter are hidden; the Tyler override workflow belongs to another family. The supported ordinary status behavior is in V02. |
| V11. Get from / Send to a position or bank in the editor | `L6VariaxEditor.OnAction` opens the position/bank menu → `OnStructuredPopupMenuSelect` → `L6PatchManager.SetCurrentPatchData` or `SetPatchData`. Get copies from the selected in-memory position/bank. Send copies to a selected position/bank, marks changed data, and can update the currently playing buffer with `0x43`. A stored write uses the separate V05 action. | Variax librarian and slot/bank actions implement local direct Get/Send and staging. Model and bank actions operate on the selected document; the ordinary working-buffer and store paths remain separate. | **Open**. Connected audition for a replaced playing entry and remaining original transfer interactions are tracked in [#402](https://github.com/guirossibrum/VariaxWorkbench/issues/402). Local transfer support is present. |
| V12. Front pickup, automatic pickup-control selection, model text and About the model | `L6VariaxEditor.OnAction` / `OnParamChange` route to `PickupToFront` and `UpdateControlValuesFromPickupModels`. Enabling Auto-select applies defaults immediately. While selected, changing either pickup model reapplies them using both model IDs. `OnPreferencesLoaded` defaults the preference to true and `OnEditorDestroyed` persists it. `OnMetaDataModified` updates text. | `front_control`, `set_auto_select_controls`, `select_pickup_model`, `model_details` and `metadata_field` provide those actions. Auto-select preserves the taper and saved tone position, replaces capacitance when applying defaults, and uses the automatic edit path. The desktop stores the preference when switched. | **Match** for the selection triggers and default values offline (#400). File persistence uses the desktop's existing preference storage. Original live gesture and send timing remain in V03. |

## Shared file, librarian and lifecycle actions

| ID and action | Original call chain and messages | Workbench call chain and messages | Finding |
| --- | --- | --- | --- |
| S01. Open, Edit, Load, Preview, shell file-open, drag a tone/model onto the editor | `L6EditorApp.OnAction` / `OnOpenFileFromShell` → `LoadFile` → `L6Librarian.OpenFile` / `EditFile` / `OpenPatch` → `OnLoadFilePatch` / `OnLoadDevicePatch` → `L6Editor.SetCurrentPatch` and `AskSave`. Local file reading itself has no device messages. Opening a selected file tone/model while connected can audition the edit buffer (P06/V04). `L6BundleBrowser.Edit` and `Preview` pass different choices to the librarian. | `Workbench::request_editor_open` routes to the family editor and the Locker/browser can preview or open a patch. Variax keeps the parked library and rejects foreign documents before adoption. The local file path and device or file browser entry points are distinct. | **Open**. #241 approves Variax's same-tab Open and explicit placing into a slot. Compare the remaining New/Open/Edit/Preview/Load prompts and connected adoption in [#401](https://github.com/guirossibrum/VariaxWorkbench/issues/401), and browser/drop/connected audition in [#402](https://github.com/guirossibrum/VariaxWorkbench/issues/402). |
| S02. Save, Save As, Save selected (export), and Save modified to file | `L6EditorApp.OnAction` / `OnEditorSaveChangesToCurrentPatch` → `L6Librarian.SaveCurrentPatch` / `SaveSelectedPatches` → file writer, with `MaybeAskRenameFileToMatchPatch` where applicable. `SaveBundle` serializes the organized library. Local. | `Workbench::request_editor_save` routes to the family save controls. Variax Save can replace the eligible opened file and Save As publishes a new copy. PODxt file/copy and Locker selected-export actions are available. Slot changes and file dirtiness are tracked independently. | **Open**. Safe atomic publication is approved by [#241](https://github.com/guirossibrum/VariaxWorkbench/issues/241) and the [#401 decision](https://github.com/guirossibrum/VariaxWorkbench/issues/401#issuecomment-7258183166) in the approved-deviations register. The original rename question and Save/Save As behavior remain in [#401](https://github.com/guirossibrum/VariaxWorkbench/issues/401); selected/modified export coverage is in [#402](https://github.com/guirossibrum/VariaxWorkbench/issues/402). |
| S03. New tone/model, fixed bundle, empty collection and folder | `L6EditorApp.OnAction` → `NewPatch`, `CreateDefaultBundle` / `ShowBundleBrowser` or `L6BundleBrowser.NewFolder`. New file/container and structure actions are local; audition of a new current patch follows P06/V04. | `VariaxEditor::new_file_menu` and the PODxt create/open flow cover the supported tone, model and container forms. The PODxt Locker browser can create folders and edit supported collections. | **Open**. Default content and new-patch adoption are tracked in [#401](https://github.com/guirossibrum/VariaxWorkbench/issues/401). Remaining folder and browser interactions are tracked in [#402](https://github.com/guirossibrum/VariaxWorkbench/issues/402). |
| S04. Copy/Paste current patch, current → swap, swap → current, exchange | `L6EditorApp.OnAction` → `L6Editor.CopyCurrentPatchToClipboard`, `PasteClipboardToCurrentPatch`, `CopyCurrentPatchToSwapPatch`, `CopySwapPatchToCurrentPatch` or `SwapCurrentPatch`. Copy is local. Application uses `L6PatchManager.SetCurrentPatchData`, updates synchronization/controls and can send a working buffer to the connected device. No stored-slot write. | PODxt `edit_buffer_menu` exposes local copy-to-Swap, apply Swap and exchange through the #393 sender; the file stage also has local swap. Variax slot copy/paste stages local data and can audition the current slot through `live_paste_completed`. | **Open**. The admitted PODxt Swap software path matches P06. Current-patch clipboard commands, prompts, copied fields and audition across editor transitions remain in [#401](https://github.com/guirossibrum/VariaxWorkbench/issues/401); library transfers belong to [#402](https://github.com/guirossibrum/VariaxWorkbench/issues/402). |
| S05. Librarian copy/paste, rename tone/model, move/swap bank, Send selected and Send bundle | `L6Librarian.actionPerformed` uses `L6Clipboard`, `L6PatchTree.RenameSelected`, `LoadSelectedFileIntoDevice` / `LoadSelectedBundleBrowserPatchIntoDevice`, or `TrySendBundle` → `SendBundle`. `L6PatchTree.ProcessDrop` → `DropPatch`/ `DropBank` for tree operations. Local copy/rename/staging changes sync flags; changing the playing entry can route through `SetPatchData`; confirmed Sync uses P07/V05. Family can restrict renaming device banks (V06 for Variax; Sharc `SendDeviceBankAttributes` provides no equivalent name write). | The PODxt Locker stages grouped swaps, insertions and browser/device copies with fixed-bank validation. Whole-bundle replacement stages every row and routes the playing tone through the existing closed edit-buffer sender. #406 preserves full PODxt metadata. The Variax librarian can stage and rename local rows and move or copy entries; Variax grouped bank and model drops preserve the source and apply one edit. Variax bank names stage independently. Sync is separate from local staging. | **Open**. PODxt and Variax grouped drops are verified offline. Connected audition (PODxt whole-bundle replacement and Variax Edit/Preview) is untested on hardware. Native Variax drag and drop and remaining single/multi-target interactions are tracked in [#402](https://github.com/guirossibrum/VariaxWorkbench/issues/402). |
| S06. Browse/export a library, tree operations, file home and windows | `L6EditorApp.ShowLibrary` → `L6Librarian.ShowBundleBrowser` → `L6BundleBrowser.Edit`, `Preview`, `NewFolder`, `Rename`, `Delete`, `Unlock`, `Save`, `MoveToFrame`, `AskClose`. `L6PatchTree.CreateTransferable` / `SaveObjectToFile` export a dragged selection. `SaveSelectedToBundleBrowser` transfers selected device entries from the local image. `L6Librarian.GoToHomeDir` and its file manager perform navigation, creation and deletion. Local unless audition/Sync is chosen. | The PODxt Locker supports one attached browser and multiple detached browsers with independent close decisions, local collection folders, file operations and selected export; tone Preview uses the closed edit-buffer sender on a verified attachment. The Variax librarian opens the file pane and multiple bundle or collection browsers with independent drafts; the first browser is attached and can move to a separate window; Edit and Preview share the enabled working-buffer path. If AskSave declines a file load, the editor resends the retained working buffer. | **Open** for owner acceptance of connected Preview/audition and native window, drag and Trash interaction. PODxt and Variax browser lifecycles are verified offline with synthetic files. Native window, picker and Trash integration use OS facilities and are allowed to differ. [Variax evidence](#variax-librarian-402) · [#402](https://github.com/guirossibrum/VariaxWorkbench/issues/402) |
| S07. Save/Export HTML, backup-bundle import and export | `L6EditorApp.OnAction` → `L6BundleHTMLExport.ShowExportHTMLDlg` → `ExportHTML`, or `L6Librarian.SaveBundle` / `OpenFile` with bundle formats. HTML and reopening/exporting a downloaded image are local. Device download in P10/V07 is separate. | Variax's formatter and the PODxt Locker produce Location/Name/Notes lists. The PODxt file-stage Export file tone list still uses Location/Tone only. The editors export and reopen supported native bundles. Checked Backup Device and Save Backup Bundle are separate device actions. | **Open**. Reconcile the PODxt file-stage HTML fields and export scope, and complete the remaining library export/replace workflow in [#402](https://github.com/guirossibrum/VariaxWorkbench/issues/402). The full-program and manifest tools are separate from the original fixed-bundle path. |
| S08. AskSave on change of patch/file, close editor/browser, Quit | `L6Editor.SetCurrentPatch` / `L6EditorApp.Quit` → `L6Editor.AskSave` → Yes/No/Cancel, Yes uses `OnEditorSaveChangesToCurrentPatch`. Cancel can re-send the current edit buffer on the patch-change path (P01/V01). Quit warns separately for unsynchronized device entries, calls `L6BundleBrowser.AskClose` on open browsers, then `Shutdown` releases the device. Save/discard prompts do not store a preset. Variax link close can send DSP on and disable relay via `L6VariaxDevice.OnClose`. | `Workbench::advance_close` presents per-family pending changes in the shared close flow, defers discards until confirmation, and then runs checked release. Family file-replacement prompts and #393/#399 Get adoption have separate routes. | **Open**. Close/Quit follows [#342](https://github.com/guirossibrum/VariaxWorkbench/issues/342); retaining dirty edits on a failed save is in the approved-deviations register ([#401 decision](https://github.com/guirossibrum/VariaxWorkbench/issues/401#issuecomment-7258183166)). Exact non-Quit AskSave, name prompt, Cancel restore and hide-versus-close semantics remain in [#401](https://github.com/guirossibrum/VariaxWorkbench/issues/401). Independent browser close is in [#402](https://github.com/guirossibrum/VariaxWorkbench/issues/402). |
| S09. Configure MIDI/device, refresh connection, preferences, window/show/hide and Help | `L6EditorApp.OnAction` → `ShowConfigureAndRefresh`, `ShowPreferences`, `ShowEditor`, `ShowLibrary`, `ShowHelp`, `ShowHelpOnline`, `ShowAboutDialog`, `ShowTipOfTheDayDialog`; librarian Configure/Reconnect routes to the app. Picker/Help/preferences are local; configuration can reconnect then refresh using P10/V07. | The shell provides native connection controls, General preference persistence, editor and librarian commands, F1/local Help and About. Tips and Debug are hidden as in the shipped builds. The local topics use marked original pictures pending replacement. | **Approved deviation** for Workbench-authored local Help under the [#403 decision](https://github.com/guirossibrum/VariaxWorkbench/issues/403#issuecomment-7258399638) in the approved-deviations register. The #403 workflows are integrated. The screenshot replacement is tracked separately in [Release deliverables](#release-deliverables). |
| S10. Search/download/upload CustomTone, Submit, update links and Run Line 6 Monkey | `L6EditorApp.OnAction` → `ShowToneTransfer`, `UploadCurrentTone`, `LoadPatchFromURL`, `OnLoadCustomTonePatch` / `OnLoadCustomToneBundle`, or `RunL6Monkey` and the software updates link. `L6SharcToneEditor.OnAction` → `NotifyHandlerOfSubmit` also routes to the online workflow. Local or network/external launcher until a downloaded patch is opened/auditioned. The editor delegates maintenance to the separate utility. | PodxtEditor and the Locker open compatible local .l6t files and bundles. Local Help describes the online availability. There is no service integration or legacy launcher. | **Approved deviation**. The [#404 decision](https://github.com/guirossibrum/VariaxWorkbench/issues/404#issuecomment-7258408527) omits CustomTone account/search/download/upload/Submit, software-update links and Monkey, with local opening retained. See the approved-deviations register. |

## Variax librarian (#402)

The shipped Windows and macOS class paths agree for
`L6Librarian.ShowBundleBrowser`, `L6BundleBrowser.MoveToFrame` and
`AskClose`. The first browser occupies the file pane, an additional browser
opens in its own window, and opening the same source focuses its browser.
`L6BundleBrowser` exposes `Edit`, `Preview`, `NewFolder`, `Rename`,
`Delete`, `Unlock` and `Save`. `L6FileBrowser` exposes
`CreateNewFolder`, `RenameSelectedFile` and `DeleteSelectedFiles`.
`L6PatchTree.ProcessDrop` routes grouped rows through `DropPatch` or
`DropBank`. `L6Librarian.OnBundleBrowserEdit` and
`L6EditorApp.OnLoadFilePatch` share the load path for Preview and Edit.
Edit brings the editor forward. The `L6Bundle.SetTargetAll` handler has no
shipped control and stays post-1.0.

Synthetic checks cover the fixed-bank swap and collection insertion and
copy cases, compatibility refusal, independent drafts and native file
round-trips. The fake working-buffer adapter verifies that the selected
file model changes only after one full audition. Under #463 the Cancel branch of `L6Librarian.actionPerformed` → `L6EditorApp.OnLoadFilePatch` → `L6Editor.SetCurrentPatch` resends the retained model with one `0x43` and keeps the selected file and its draft. Hardware verification is pending. Native window interactions and the OS Trash
adapter were checked at source level.

## Variax live control dispatch (#398)

Workbench 1.75 links `L6VariaxEditor.OnParamChange` to
`L6Editor.HandleParamChange`, `L6PatchManager.ChangeParam`,
`L6VariaxPatchManager.SendDeviceParamChange` and
`L6VariaxMIDITranscoder.EncodeParamChange`.

| Shipped editor control | Working-buffer action and offline reference |
| --- | --- |
| Body and either pickup model | `EncodeEBDifference`. Pickup defaults, when enabled, are applied with the pickup model in one change by `UpdateControlValuesFromPickupModels`. Enabling the preference applies the defaults once. |
| Pickup enable, wiring, slider or dial for pickup position, angle or level, and pickup-position choices | `EncodeEBDifference`. When disabling the only active pickup, `OnParamChange` first enables the other pickup, then disables the requested one. Bringing a pickup forward changes only the editor view. |
| Volume and tone pot resistance, capacitance, taper, and Save Tone Position | `EncodeEBDifference` when the rendered program changes. |
| Tone position | CC 79 with the normalized value multiplied by 127 and truncated. `EncodeParamChange` leaves the program-image baseline alone. `OnParamChange` accepts a physical tone input only with saved tone enabled, and it makes no outgoing CC. |
| Tuning Enable | `EncodeEBDifference` for the muted transition using the new tuning state, then `EncodePatch` for the final program. |
| Individual pitch shifts, detune and mix, shifts for all strings, a tuning preset, linked mix and resets | Changed samples use `EncodeEBDifference`. `ShiftTuning`, `SetAllStringShift`, `SetAllStringDetune` and `SetAllStringMix` send after updating all affected strings. A preset that enables tuning uses the tuning transition. The link preference alone changes only the editor. |
| Open or select a whole local model, manual Send, and physical selection of a dirty destination | `L6VariaxPatchManager.SendDeviceEditBuffer` uses `EncodePatch` for one `0x43`. A physical selection of a synchronized destination has no outgoing program message. |
| Model name, author, front pickup and unchanged controls | Local only at the time of the action. `EncodeEBDifference` also suppresses empty changes when file values produce identical program words. |

The original calls the parameter sender synchronously from the Swing action
handler, so AWT can coalesce pending mouse-movement and drag events while the
handler is busy. The Rust worker starts the first edit immediately and replaces
adjacent pending samples for the same continuous control with the newest
sample. Discrete actions keep their order. The original MIDI manager's
SysEx coalescing is separate: it assembles pieces of a single message before
native submission when enabled. The attachment-scoped link performs identity,
bridge/session setup and checked release.
**Match** for the scoped offline live sends.
The original and the ordinary Rust editor send without a difference ACK
wait or program read-back. Explicit verification remains in its owner
procedures. A synchronized recalled slot supplies the rendered difference
baseline, and a whole-model audition establishes the first baseline when
the working buffer has no known program.

#### Live send pacing (#430)

The macOS i386 Workbench 1.75 MIDI library's JNI send entry (`0x2626`)
passes wait mode 0 for attached Line 6 hardware. `MIDIEngineBase::SendSysex`
(`0x3a0a`) passes consecutive slices of up to 256 bytes to
`SendSysexNoChunking` (`0x38b4`). Wait mode 0 skips that function's
byte-count-based sleep. There is no guitar ACK wait in the Java live-send
path. A full frame has 6,566 bytes in 26 such slices. A `0x3B` frame carries
only the changed 24-bit words and their run headers. A difference that
changes no program words sends nothing. When the working buffer is unknown,
Rust needs an initial full upload to establish the baseline.

On Build 746 the Linux direct relay took about 3.29 s to submit one full
program and about 55 ms for a typical shift. The relay endpoint is full-speed
USB with a 16-byte maximum packet and descriptor interval 5. One full
program needs 411 interrupt transactions. Build 746 slept 5 ms after every
transaction, so the sleep calls alone requested 2,055 ms. A 4 ms effective
USB scheduling interval is consistent with the observed ~8 ms packet cycle
because the sleep misses one poll. That timing model gives 3.289 s before and
1.644 s after for a full upload. With 5 ms polls and no host sleeps the full
upload would take about 2.06 s. The USB adapter uses synchronous completion
for each packet. This model estimates host submission, and the original
native sender has zero explicit pacing delay on the Line 6 hardware path.
The physical PODxt-to-Variax link throughput and guitar DSP reload time are
unmeasured. For comparison, standard serial MIDI at 31.25 kbit/s with ten
bits per byte would carry the full frame in 2.10 s.

Body and pickup selectors now transmit the variable-length difference
instead of a full program when a baseline is available. A whole-model
audition and the final unmuted half of a tuning toggle still require the
full transfer. The predicted USB submission for a difference scales with
its packet count, including the separately framed header and terminator.
The held editor checks for pending commands between receives of up to 8 ms
instead of up to 100 ms. Fake timing and framing cover the native-paced
path. Acoustic timing and owner acceptance on the physical rig remain
pending.

`PCFilterThread.OnPC` and `DoPC` keep the last physical program and
settle for 300 ms on a synchronized destination or 1 s on an unsynchronized
one. `L6VariaxPatchManager._OnCC` filters tone and volume through 250 ms
after the change. GUI and CLI share the send procedures. The CLI checks
one submitted draft at a time through the existing typed command.

#### Pitch shifts with alternate tuning disabled (#432)

In the Windows Workbench 1.75 archive, CFR's
`modules/variax/editor/L6VariaxEditor.java` shows `OnParamChange`,
`ShiftTuning` and `SetAllStringShift` forwarding shift edits through the
normal parameter path. In `modules/variax/device/L6VariaxMIDITranscoder.java`,
`GeneratePatch` writes all six signed shifts to metadata even when
`0x2050000` (Alternate Tuning Enable) is false. `EncodeParamChange` invokes
`EncodeEBDifference` without testing the tuning state. `EncodeEBDifference`
sends `0x3B` when program words change and sends nothing for an empty
difference. Only a change to `0x2050000` renders the muted transition and
then calls `EncodePatch` for the unmuted `0x43`. The Windows and
macOS archives have byte-identical `L6VariaxEditor`, `L6VariaxPatchManager`
and `L6VariaxMIDITranscoder` classes. Workbench seeds the difference
baseline when `L6VariaxPatchManager.OnSetCurrentPatch` selects a synchronized
slot. It calls `UpdateEBData`, which tells the transcoder to record the
rendered patch as the current guitar image.

In Build 750 the startup library sweep sent the PC to recall a stored slot.
The editor discarded that baseline when it opened the downloaded library,
then Follow briefly lost verification on the same attachment. The first
shift with tuning disabled used an unknown-baseline upload and took 2,174 ms.
The editor now retains the recalled baseline through publication and a
temporary verification lapse on the same still-present attachment when no
command is in flight. The editor establishes this baseline after a
successful stored-slot recall and clears it on detach or attachment change.
Offline sends confirm that a single disabled shift changes one metadata word
and that enabling tuning sends the muted difference and a full program with
the edited pitch. Owner rig timing remains pending.

Structured Send records for Variax and PODxt include the request kind,
`payload_bytes`, `usb_packets` and `changed_words`. A Line 6 SysEx payload
excludes the manufacturer envelope and terminator, a universal SysEx payload
excludes the start and terminator, and short MIDI messages count all bytes.
For example, a Variax `0x43` logs 6,561 payload bytes and 411 interrupt
packets. The packet count includes the actual transport write boundaries
and describes the complete submission even if a send fails partway. It is
null on routes whose driver or OS owns packet framing. Only Variax `0x3B`
records have a changed-word count.

## PODxt Live tuner (#314)

**Approved deviation** for the two popup presentations. The tuner exchange
and control flow match offline. Native acceptance remains under #314.

The shipped Windows and macOS class files for the following call chains
match byte for byte. This is static package evidence.

- **Open and close.** `L6SharcToneEditor.OnInit` registers the tuner toggle
  and Editor → Tuner in its busy-disable group. `L6Editor.AddEditorMenuItem`
  assigns the platform menu accelerator, Ctrl+T on Windows and Command+T
  on macOS. `L6SharcToneEditor.OnAction` toggles `ShowTuner` and
  `HideTuner`. `L6TunerDisplay` binds the same accelerator and the Close
  button to `Hide`. The title-bar close runs `L6Dialog.processWindowEvent`
  and `Close`. `L6TunerDisplay._Show` holds the MIDI lock around the
  modal dialog, starts the polling thread and calls `SetTunerMode`.
  A normal close stops polling and sends one CC 69 value 0 after the
  CC 69 value 127 sent for opening. `L6SharcToneEditor.OnTunerClosed`
  clears the active dialog and toolbar toggle.
- **Poll.** `L6TunerDisplay.TunerThread.Run` calls
  `L6SharcToneDevice.GetTunerNote` and `GetTunerDeviation` in that order.
  `QueryGlobalValue` sends one `03 57` for each of globals 22 and 23.
  It reads the indexed replies, commonly `03 56`, and waits for 100 ms
  of MIDI silence per query. `L6MIDIManager.WaitForSysexData` and
  `QueryGlobalValue` dispatch unrelated MIDI and start a fresh wait.
  After each pair, the dialog uses four 62 ms sleeps to interpolate the
  needle before the next pair. The thread runs for the lifetime of the
  dialog. Enable state comes from the mode write and the incoming notice.
- **Physical notices.** `L6SharcTonePatchManager.OnCC` and `OnSysex`
  route plain and wrapped CC 69 to `L6SharcToneEditor.OnTunerMode`.
  Values above 63 call `ShowTuner` and can enter the same write-on path.
  Lower values call `HideTuner(false)`, which suppresses the off echo.
  An on notice while the dialog exists leaves the existing dialog in place.
- **Workbench.** The menu, toolbar, and Ctrl/Command+T share the typed
  tuner actions. The editor and `device tuner podxt` use the existing mode
  and pitch messages with the traced silence wait and 248 ms post-pair
  interval. The editor sends enable before issuing the first query so the
  original's two threads cannot race for the device busy flag. A physical
  off ends an active session without echo. Device-on auto-open is untested on hardware.
  The approved popup presents the received pair in both views and
  preserves checked cleanup feedback for X/Escape. Rig Check keeps its
  own deadline and explicit off cleanup.

## Editor backups and read-backs (#405)

**Match** for ordinary editor traffic in this table. V07 records the
exceptional cleanup decision. Transport identity,
checked release and the rig lease apply to both families. Variax live and
working-buffer sends need no library backup. Stored writes require verified
G5 backup evidence and the approved restore procedure. The checked owner
test paths have their own read-back procedures.

| Action | Original call chain | Rust path and message scope |
| --- | --- | --- |
| Variax Send Edit Buffer and whole-buffer audition | Workbench 1.75 `L6EditorApp.OnAction` → `L6PatchManager.SendEditBuffer` → `L6VariaxPatchManager.SendDeviceEditBuffer` → `L6VariaxMIDITranscoder.EncodePatch`. | `LiveEdit::start` → `EditorDevice::send` or CLI `variax_live::send_buffer` → `PreparedSend::send_on` → `write::edit_editor`. One `0x43`. The former full-buffer verification capture was removed. |
| Variax live program edits and alternate tuning | `L6VariaxEditor.OnParamChange` → `L6Editor.HandleParamChange` → `L6PatchManager.ChangeParam` → `L6VariaxPatchManager.SendDeviceParamChange` → `L6VariaxMIDITranscoder.EncodeParamChange` → `EncodeEBDifference`, followed by `EncodePatch` on a tuning transition. | `LiveEdit::start` → `EditorDevice::send` → `PreparedSend::send_on` → `write::edit_editor` uses the last sent program for `0x3B`. A tuning transition emits the muted difference then the final `0x43`. The former baseline capture, difference acknowledgement wait and full read-back were removed. Control mapping and gesture cadence are covered by #398. |
| Variax Get Edit Buffer | `L6EditorApp.OnAction` → `L6PatchManager.RequestEditBuffer` → `L6VariaxPatchManager.RequestDeviceEditBuffer` → `RequestDevicePatch` with no position. | `EditorDevice::get` → `get_on`, or CLI `downloads::read_edit_buffer` → `procedures::read_editor_buffer` → `read_editor_patch`. Two 32-word `0x3C` requests at 851 and 883 with a 2.5-second SysEx wait. The former 35-span capture and retries were removed. The subsequent patch-adoption flow is listed below. |
| Variax Write to device and Sync modified | `L6Librarian.actionPerformed` → `L6EditorApp.SyncDevice` → `L6PatchManager.Synchronize_Write` → `Synchronize` → `SendPatch` → `L6VariaxPatchManager.SendDevicePatch` → `SendDeviceEditBuffer` and `WaitForAck`. `BeginSendPatchBlock` and `EndSendPatchBlock` bracket the selected models. | GUI `procedure_device::sync` and CLI `variax_sync::run_prepared` → `sync_on` → `write::editor_patch_block` and `store_editor_patch`. One DSP bypass pair for the batch. Per model, `0x43`, 100 ms, one `0x61` and one 15-second wait for `0x71`. The first missing or unexpected ACK stops the batch. Earlier acknowledged results are retained. The former saved-slot comparison, post-write read-back and two-minute diagnostic hold were removed from editor transactions. |
| Variax Read unmodified and Sync revert | `L6Librarian.actionPerformed` → `L6EditorApp.SyncDevice` → `L6PatchManager.Synchronize_Read` → `Synchronize` → `L6VariaxPatchManager.RequestDevicePatch`, bracketed by `BeginGetPatchBlock` and `EndGetPatchBlock`. | GUI and CLI `sync_on` → `write::editor_patch_block` and `procedures::read_editor_patch`. One DSP bypass pair. Per model, a PC then the two metadata requests used by Get. The former 35-span read was removed. |
| PODxt single-slot editor write, partial #394 | Line 6 Edit 3.06 `L6PatchManager.SendPatch` → `L6SharcTonePatchManager.SendDevicePatch` → `L6SharcToneMIDITranscoder.EncodePatch`. `EndSendPatchBlock` sends the commit and waits for the result. | `StorePanel::start` → `store_transaction` → `podxt::store_editor_tone`. One addressed `03 71`, one `03 72`, then `03 50` or `03 51`. Each unrelated SysEx starts another seven-second wait. The acknowledged outgoing tone updates the local slot after checked release. The former two addressed reads were removed. |
| PODxt Locker batch Sync (#394) | Line 6 Edit 3.06 `L6EditorApp.SyncDeviceTask.PreTask` and `DoTask` → `L6PatchManager.Synchronize_Write` → `Synchronize` → `SendPatch` → `L6SharcTonePatchManager.SendDevicePatch` and one `EndSendPatchBlock`. | GUI and CLI share `podxt::store_editor_block`. The complete backup and selected baselines are validated locally. One overwrite confirmation covers the block. A cancellation during the send loop commits the dispatched prefix. Device acknowledgement updates the local stored image after checked release. |
| PODxt Locker Backup Device and revert (#394) | `L6EditorApp.BackupDeviceTask.DoTask` → `L6PatchManager.RequestBundle` → `L6SharcTonePatchManager.RequestDeviceBank`. `L6EditorApp.SyncDeviceTask.DoTask` → `Synchronize_Read` → `Synchronize` → `RequestDevicePatch`. Both ultimately call `L6SharcTonePatchManager.RequestPatch`. | GUI and CLI share `podxt::read_editor_slots`. One addressed `03 73` per attempt, waiting for the `03 74` dump and the `03 72` marker on PODxt Live, with three one-second silence waits. An unrelated SysEx restarts the wait. Backup Device saves a separate file after a complete read. The visible Get Bundle button calls `L6Librarian.SaveBundle`, which exports the current image locally. |

The shipped Windows and macOS `L6Librarian` expose Sync, Write to device,
Read unmodified from device, and Get Bundle. `L6EditorApp.OPT_SHOW_LIST_IN_SYNC_DIALOG`
is true, so the no-checklist `SyncDialog` presentation is inactive.

After successful Sync write, `L6EditorApp.SyncDeviceTask.DoTask` calls
`L6SharcToneEditor.OnPostRefresh(false, false, false)` and then uses
`L6PatchManager.SetCurrentPatch` for the current device patch.
A synchronized patch calls `L6SharcTonePatchManager.ChangeDeviceProgram`.
An unsynchronized patch calls `L6PatchManager.SendEditBuffer` →
`L6SharcTonePatchManager.SendDeviceEditBuffer`. #394 reuses the cached
current patch from Refresh and the editor buffer sender. The send uses
the same link after the store acknowledgement, with no global, pack
or read-back requests. The CLI Locker can supply its current device patch
explicitly with `--current SLOT`.

Targeted setup and tone assignment in #395 can call
`LivePanel::stage_locker_patch_marked`. Line 6 Edit
`L6SharcToneEditor.GetSendCurrentPatch` uses `L6PatchManager.SetPatchData`
for a target patch. `L6SharcToneEditor.SaveAsAmpSetup` and `SaveAsFXSetup`
explicitly call `SetPatchSyncStatus`. Each marks the destination
unsynchronized even when its payload already matches. The change-only
Locker hook follows the no-change rename behavior in `L6PatchTree.RenameSelected`
and `L6EditorApp.BundleStructureValidator.ValidateRename`. Whole-bundle
replacement in #406 uses the same marked staging as the targeted transfers.

### Coverage of the remaining baseline routes

- **PODxt startup and Refresh (P10):** #397 implements first-refresh
  program and edited globals, and imports the working buffer only when
  reported edited. P01 documents the channel click after startup.
- **PODxt buffers and controls (P02, P03, P06):** #390, #391 and #393
  landed the ordinary notification reads, direct gestures and buffer
  exchange. File transition and AskSave remainders remain in S01–S04/S08.
- **Variax librarian (V04–V07):** #399 and #205 landed the shared
  transfer and post-task playback flows. The normal task sequences
  match offline. Exceptional DSP cleanup is the V07 approved deviation.
  Owner admission and the checked startup path are recorded there.

### Global string levels (#206, V08)

**Match** for the exposed dialog and shared CLI sequences offline.

`L6VariaxStringVolumeDialog.Show`, `SendVolumes` and `OnAction` use
one starting RAM read and no further RAM queries during preview or
completion. The editor and ordinary CLI keep the starting levels in
memory. The test command retains the separate verified RAM
backup, preview read-back and pre-store comparator.

## Variax librarian task evidence (#399)

**Approved deviation** for the exceptional Refresh exits described below.
The normal sequences match offline within V04–V07.

The shipped Workbench 1.75 has the librarian Refresh button, Save Backup Bundle
in Transfer, and Get Edit Buffer in Transfer and Editor.
`L6Librarian` wires the Refresh button to `OnRefreshDevice`.
`L6EditorApp.AppMenuBar` registers the two Transfer commands and
`L6EditorApp.UpdateCommandsEnabled` enables them on a connected, idle editor.
`L6Librarian.SaveBundle` implements Transfer → Get Bundle as an export of
the in-memory fixed bundle. Get Selected also exports from that image.
`L6VariaxPatchManager.RequestDeviceBank` is an internal loop step. The shipped
menu exposes no standalone live download of one bank. The PODxt Live and
Line 6 Edit 3.06 path belongs to #397.

| Action | Workbench 1.75 source and task traffic |
| --- | --- |
| Get Edit Buffer | `L6EditorApp.OnAction` → `L6PatchManager.RequestEditBuffer` → `L6VariaxPatchManager.RequestDeviceEditBuffer` → `RequestDevicePatch`. No PC and no DSP switch. Two 32-word `0x3C` reads at 851 and 883. Each wait is 2.5 seconds and starts again after an unrelated SysEx. A metadata timeout throws. `L6Editor.SetCurrentPatch` then calls `AskSave`. Acceptance adopts a standalone working model and sends one `0x43`. Cancel keeps the prior model and can resend that buffer. Desktop reads before prompting. CLI `--edit-buffer` captures to a file and `--adopt-edit-buffer` selects the enabled playback. |
| RequestDeviceBank | `L6VariaxPatchManager.RequestDeviceBank` reads five slots in bank order. Each `RequestDevicePatch` sends a PC followed by the same two metadata requests. `RequestBankName(-1)` sends one `0x6D` with the fifth slot still selected. It starts a new one-second wait after each unrelated SysEx. Silence gives a null name, represented by a blank BINF field. The 200 ms PC-to-name delay belongs to `RequestBankName(bank)`, used by `RequestDeviceBankAttributes`. |
| Refresh | `L6EditorApp.RefreshDevice` → `L6PatchManager.RefreshBundle` sends DSP bypass `0x4C 01`, reads 12 banks, and sends DSP enable `0x4C 00` on normal completion. `L6VariaxDevice` enables `needs_eb_after_refresh`. `L6EditorApp.RecallPatchAfterRefresh` first sends the working buffer, then `L6EditorApp.DeviceTask.Task` calls `L6VariaxPatchManager.OnPostDeviceTask` → `L6PatchManager.SendEditBufferOrPC`. Restored sync flags cause a PC when the current model has a device position. An unpositioned working model is uploaded again. |
| Save Backup Bundle | `L6EditorApp.BackupDeviceTask.PreTask` chooses the file before the sweep. `DoTask` → `L6PatchManager.RequestBundle` reads the same 12 banks with DSP active, then `ResetBundleAuthor` and `L6IFFUtils.SaveFile` write the fixed native bundle before post-task playback. `L6VariaxWorkbenchApp` sets the default bundle extension to `.vwb`. `L6Bundle.WriteIFFContainer` and `L6PatchBank.WriteIFFContainer` define the fixed bundle and bank fields. The file contains model settings. G5 full-program backup remains a separate procedure. Rust saves atomically to a new path. |
| Write, Sync and Read unmodified | `L6EditorApp.SyncDeviceTask.DoTask` → `L6PatchManager.Synchronize_Write` or `Synchronize_Read`. For a write and a positioned current entry it calls `SetCurrentPatch` after the batch. `L6EditorApp.DeviceTask.Task` then calls `OnPostDeviceTask` after a non-throwing, non-cancelled task. A synchronized position uses one PC per playback. An unsynchronized or unpositioned model uses `0x43`. A thrown read error or silent store ACK stops post-task playback. A clean stop finishes the in-progress patch, ends the DSP block and can reselect the current position. It skips the later post-task playback. This sequence is enabled under #463. |
| Stop or timeout | `RequestDeviceBank` checks Stop after a complete metadata pair. A mid-bank stop returns a null bank. `RefreshBundle` accesses this bank before its outer Stop check and exits with an exception. A stop after a completed bank takes its name-based PC branch, using the last matching model or PC 55 when no name matched. The subsequent refresh callback can upload the working buffer, while `DeviceTask.Task` skips post-task playback. These exits skip the normal DSP-enable command. Quit and Configure can request Stop. A MIDI timeout closes the device through `L6EditorApp.HandleAppException`, then `L6VariaxDevice.OnClose` attempts DSP enable. Other errors can leave the original device open with DSP bypassed. After Stop, `RequestBundle` keeps prior completed banks and still visits the first slot of each remaining bank. `L6IFFParser.WriteObject` skips null banks. The Rust save reports the resulting partial bundle. |

The existing desktop startup queue and download publication remain in place
for #384 and #310. For #421 the connection download uses the starting
metadata to rebuild the starting working model. The name-based reselection
is reached only at a stopped bank boundary.
A completed sweep can publish after successful release even if playback
reports an error. The explicit librarian task uses the current editor model
and slot state for playback. USB attachment verification, the rig lease and
checked release are shared transport requirements.

### Refresh, Sync and librarian Cancel transcript changes (#463)

The following sequences describe the application traffic inside the checked
bridge/session. The sweep includes one PC and two `0x3C` requests for each of
60 presets and one `0x6D` request per bank.

| Branch | #460 baseline | #463 fake transcript |
| --- | --- | --- |
| Startup Refresh | Normal sweep, DSP enable, name-based PC. The family playback fixture also sent two full uploads after that PC. | Normal sweep, DSP enable, two `0x43` uploads of the captured working model. Bank-boundary Stop keeps the name-based PC and one `0x43`; checked release restores DSP. |
| Positioned Sync write stopped during the first patch | Playback switch refused. The cancelled batch had no current-slot reselection. | One `0x43`, 100 ms, one `0x61`, one `0x71` acknowledgement, DSP enable, then one PC. A complete write plays the synchronized position twice. Missing ACK restores DSP without playback. |
| Librarian Save Changes Cancel | Load cleared without a working-buffer send. | One full upload of the retained draft, with zero destination uploads or stored-slot writes. |

`L6VariaxPatchManager.PCFilterThread.DoPC` calls
`L6Editor.OnMIDIPatchChange`, which enters `L6Editor.SetCurrentPatch` and
`AskSave`. The remaining #463 work is the applicable Save/Discard/Cancel
decision and held-session CLI replay of an unsynchronized slot. The Follow
draft replay switch remains closed.

### Approved deviation for exceptional Variax library exits

On 2026-11-29 the owner approved restoring DSP during checked release after a
stopped or failed Refresh. The shared desktop and CLI procedure sends
`4C 00` before guitar session off, PODxt bridge off and native release if
Refresh bypassed DSP and skipped its normal End. A stop inside a bank
discards the incomplete bank and ends without a publication or playback. A
stop at a bank boundary still selects the last name match or program 55, then
re-sends the working buffer before release. Sync likewise restores DSP during
checked release if an error skips End, including a failed store or invalid
acknowledgement. Fake transport verifies the message order. Rig acceptance
remains pending. [#399 owner decision](https://github.com/guirossibrum/VariaxWorkbench/issues/399#issuecomment-7258478169).

## PODxt targeted patch transfers and setup saves (#395)

**Match** for the P08 transfer and save sequences offline.

Line 6 Edit 3.06 exposes all four commands in
`L6SharcToneEditor.OnInit`. Its PODxt Live constructor branch leaves the
Flex III/HD147 restriction off, so FX Setup is available. The adjacent
Randomize/Mutate option is disabled in this build. Line 6 Edit has no
Practice command. The [#414 owner decision](https://github.com/guirossibrum/VariaxWorkbench/issues/414#issuecomment-7260654220)
removes Workbench's synthetic examples from the GUI and CLI.

| Action | Original sequence | Offline Workbench scope |
| --- | --- | --- |
| Get current patch from | `GetSendDialog` lists the Tone bank. `L6SharcToneEditor.GetSendCurrentPatch` → `L6PatchManager.SetCurrentPatchData` copies models from the in-memory slot, retains current name/metadata, marks dirty/unsynchronized, then sends the edit buffer. A same-object selection is a no-op. A send exception leaves the local edit in place. | Uses the staged-aware cached Tone and the shared model-copy operation. One `03 74 0A` frame follows checked identity, with a separate closed switch. |
| Send current patch to | `GetSendDialog` lists the Tone bank. `GetSendCurrentPatch` → `L6PatchManager.SetPatchData` → `L6Patch.CopyFrom` copies the patch and marks the destination unsynchronized. The selected attached patch is the same object and returns early. Other selections stage for Sync. | Stages the full destination document in the Locker, including its name and file metadata (#406). |
| Save Amp Setup | `L6SharcToneEditor.SaveAsAmpSetup` → `L6ParamMap.GetModelIndex` selects the current amp model's fixed slot. Declining Overwrite cancels. Accepting Overwrite copies all models, retains the destination name and marks it unsynchronized. A second Yes requests `L6PatchManager.SendPatch`. | Declining Write keeps the local draft. Immediate Write verifies the local backup and uses one addressed `03 71`, one `03 72` and the `03 50` / `03 51` result through `store_editor_tone`. On missing or negative ACK, the slot remains staged and its flash state is unknown. The separate flash switch is closed. |
| Save FX Setup | `L6SharcToneEditor.FXSetupSaveDialog.OnButton` selects an FX slot and uses the existing name if the entered name is empty. `SaveAsFXSetup` copies all models and marks the renamed slot unsynchronized. | Local setup draft for Sync. Cancel sends nothing. |

## PODxt Librarian setup apply and device image (#406)

**Match** for setup apply and local device-image lifetimes. **Open** for
whole-bundle audition, counted with S05.

The shipped Windows and macOS builds expose Edit, Preview and double-click
from the device patch tree through `L6Librarian.OpenPatch` and
`L6EditorApp.OnLoadDevicePatch`. `L6SharcToneEditor.OnSetCurrentPatch`
checks installed models, then applies the selected setup to the current
tone through `CopyParam`. It calls `SendEditBuffer` once and updates the
dirty status. The current tone retains its name, tags and position.

- **Amp Setup** copies amp model, drive, bass, middle, treble, presence,
  channel volume, cab model, mic, room level, bypass volume and EQ
  frequency/gain words. `L6SharcToneParamMap.GetEQParam` also copies
  bands 5 and 6 in memory. The PODxt Live device payload has fields for
  bands 1–4. EQ enable and amp enable stay with the current tone.
- **FX Setup** copies compressor enable, threshold and gain, gate enable,
  threshold and decay, stomp enable/model and knobs 2–4, Mod and Delay
  enable/model, mix, NOTE, knobs 2–5, routing and speed/time, and reverb
  decay, enable, mix, model, routing, predelay and tone. Tempo, EQ,
  pedal settings and Variax link settings stay with the current tone.

Workbench exposes setup apply from a device setup row and through the
`device-locker apply-setup` command. Both use the #395 working-buffer
sender and its closed switch. The desktop shows the installed-model
substitutions before the upload, as in
`L6SharcToneEditor.CheckPatchForInstalledModels`. Offline tests exercise the exact payload
subset, one upload and the current patch's unsynchronized marker.

`L6PatchManager.SetPatchData` → `L6Patch.CopyFrom` retains full patch
documents in the device bundle. `L6SharcToneMIDITranscoder.EncodePatch`
has 32 name bytes while `DecodePatch` reads 16. A successful store keeps
the original in-memory entry. `L6PatchManager.RefreshBundle` replaces
entries with device data. Workbench follows that lifetime for full names
and file metadata in the Locker, including exports and copies.

`L6Librarian.SendBundle` reaches
`L6PatchManager.ReplaceBundleData` → `SetPatchData` for each entry before
it offers Sync. Workbench stages all 299 entries, including identical
entries. The original can also audition the currently positioned tone while replacing
the bundle. That audition remains open in [#402](https://github.com/guirossibrum/VariaxWorkbench/issues/402).

## Release deliverables

- **Open — Help pictures.** #403 supplies a replaceable source for the
  marked placeholders. Replace them with current Workbench screenshots
  and update the Help and asset provenance. [#407](https://github.com/guirossibrum/VariaxWorkbench/issues/407)
- **Open — Linux Flatpak.** The release scripts package conventional Linux,
  macOS and Windows targets at the reviewed revision. #408 adds a pinned
  offline Flatpak build, documented host USB setup and XDG data paths,
  packaging verification and native installation and device verification. [#408](https://github.com/guirossibrum/VariaxWorkbench/issues/408)

## Scope notes and evidence limits

- The legacy apps share support code for other hardware. Variax Workbench's
  **Tyler** menu is gated to a different device ID by
  `L6VariaxWorkbenchApp.UpdateCommandsEnabled`. Its `BackupAltTune` /
  `RestoreAltTune` routes to `L6VariaxDevice.GetTuningPresets` /
  `StoreTuningPresets` (indexed `0x1B` request/reply and `0x26` writes with
  acknowledgement). Those are distinct from V09's local tuning presets.
  Ports for unrelated products, unsupported target models, and commands
  available only under debug configuration are outside the two scoped
  hardware/editor combinations. Ordinary controls reachable on those two
  combinations remain in scope.
- Native route availability is an allowed transport difference. On Linux and
  macOS, Variax working-buffer sends and synchronized preset selection use
  the same adapter on the held USB interface. The editor Get command and
  the existing Variax Sync dispatcher retain their Linux route. Native route
  coverage and functional sequencing are separate acceptance criteria.
  [Platform boundaries](product-vision.md#platform-and-device-boundaries)
- Debug MIDI/console commands in `L6EditorApp.OnAction` are development
  facilities. Workbench provides redacted session diagnostics. The audit
  does not compare debug consoles as editor functionality.
- This is a source-level action inventory. Parameter rows share a dispatch
  chain and point to the per-control evidence. Pack/model-dependent domains,
  service availability, and called native code need additional evidence
  where flagged. The tags do not unlock a hardware gate or a per-path
  switch. Original behavior, program checksums and GUI flow can be exercised
  offline before hardware verification.
- G5 backup, the recorded coefficient decision, the applicable
  restore procedure still apply to stored writes.
  Where matching an original would alter an approved operation, the
  follow-up asks for an owner decision before implementation changes it.

## After 1.0

The owner permits further features and improvements after 1.0. These
candidates are beyond original-editor parity. Where an existing feature
overlaps normal editor behavior, the corresponding parity row still
governs the 1.0 workflow. Existing approved workflows and supporting
diagnostics remain subject to their own decisions.
[Owner follow-up](https://github.com/guirossibrum/VariaxWorkbench/issues/389#issuecomment-7257175468)

- Host USB audio recording, DAW routing, monitoring and re-amping.
- The hidden String Volume Setup Piezo audition branch (V08).
- Randomize and Mutate (P09, #396), hidden in the shipped Line 6 Edit 3.06 menus.
- Additional Variax and POD generations with independently verified editors.
- Optional advanced practice editing, staged multi-control Apply and Undo,
  persistent channel drafts, and broader reversible collection editing.
- Verified full-program archives, manifest interchange, offline inspection,
  and optional recovery assistance beyond the original library workflows.
- Named pickup setups and coefficient-definition reload. Both shipped builds
  contain `L6VariaxEditor.AddPickupPreset`, `LoadPickupPresets` and
  `SavePickupPresets` with no caller. `L6VariaxPickupPresets.AddPreset`
  records a name, body ID, and two pickup model IDs, enables, positions and
  angles. `Load` / `Save` use a local PKPS list with PKP chunks. The shipped
  position dialog never reads this list, and the library exposes no user
  apply or delete workflow. The reload branch in `L6VariaxEditor.OnAction`
  has no menu or control. `OnInit` creates the optional DSP meter only when
  its flag is enabled. The shipped app leaves that flag off.
- New library search or sharing services beyond the original CustomTone
  outcomes, if the owner reopens online-service work under the S10 disposition.
