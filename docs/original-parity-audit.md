# Original editor functionality for release 1.0

Audit baseline **b7bb7ea2852e3225b6a3c566c93885217c03ddd6** (Build 691).
References are Line 6 Edit 3.06 with PODxt Live and Variax Workbench 1.75 with
Variax 300/600, using the local Windows Java decompilations. The shared
`L6Editor`, `L6EditorApp`, `L6Librarian` and `L6PatchManager` paths apply to
both unless a row names a family branch. This is a static audit, corroborated
where indicated by existing reference transcripts and fake transports. Native
ordering, sound and persistence require separate owner evidence. The
[release gate](product-vision.md#release-10-parity-gate) and
[owner's selection flow](https://github.com/guirossibrum/VariaxWorkbench/issues/386#issuecomment-7257167070)
govern the comparison. The [third selection trace](https://github.com/guirossibrum/VariaxWorkbench/issues/386#issuecomment-7257244277)
supersedes the earlier interpretation of repaint. The selection rows also
record the verified #386 merge after the baseline.

**Match** covers the behavior stated in the row. **Deviation** means a path
exists and behaves differently. **Missing** means an original action or
outcome has no equivalent in the scoped editor. A closed entry point is
identified explicitly even when its software path exists. Differences are
**(a)** connection/transport/driver/OS integration, **(b)** expressly approved
behavior with its decision, and **(c)** unapproved or awaiting a parity
decision. An older merge or hardware test plan proves its own scope only.
Each class (c) row points to a draft in [the follow-up texts](original-parity-follow-ups.md)
or to existing assigned work. IDs let those issues cite this snapshot.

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
3. **Rust click.** `LivePanel::recall` → `Editor::recall_with_cache` →
   `podxt::try_cached_recall`. It opens/drains and identifies, checks globals
   17/28 (`03 57`), sends PC, consumes MIDI during the ~400 ms load window,
   probes 17/28 again, and then displays the destination. The eligible
   source has live attachment-scoped save coverage. Selection offers Cancel
   while this job runs. The fallback
   `recall_live_channel_observed` → `recall_live_channel_checked` queries
   global 17, `03 75` current tone, `03 73` saved source/target as needed,
   and `03 0E` pack state, rechecks the playing tone/channel, and may ask
   before leaving a dirty channel. `select_editor_channel` then sends PC,
   waits/listens, and verifies the read-back before publishing. A
   same-channel request can return without a PC. A failure after the send
   keeps the last verified display and requires refresh.
4. **Rust footswitch.** `Follow::start` and `podxt::follow_window` observe
   PC, then the Follow/edit path uses `get_editor_buffer_tracking_reply`
   to read the playing tone. Automatic draft replay is disabled by
   `AUTOMATIC_DRAFT_REPLAY_APPROVED`.
5. **Match for visible ordering.** Both successful baseline recall
   paths publish after the PC. Merged #386 (`724595fa`) makes the eligible
   path a single PC through `send_cached_recall` before display, removes
   Cancel and serializes clicks FIFO. **Deviation for remaining behavior.**
   (a) Checked link ownership and identity on the fallback. (b) #386
   explicitly retains the checked fallback for ineligible sources and keeps
   automatic draft replay switched off until its owner test. The fallback
   still reads before and after sending, and publishes only after verification.
   Changing when that fallback sends relative to the preflight reads is a
   separate owner decision. [Fallback trace](podxt-channel-switch-audit.md#owner-proposal-for-the-checked-fallback)
   (c) Physical selection's extra read and final draft-replay parity remain in
   #386 and P02. [Approved and merged flow](https://github.com/guirossibrum/VariaxWorkbench/issues/386#issuecomment-7257225508)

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
   last PC. No PC echo. A destination with unsynchronized data can be
   uploaded. `OnPostDeviceTask` calls `SendEditBufferOrPC`.
3. **Rust click.** The selection code in `guitar.rs` changes the document
   and display before `live_select_explicit`. It sends zero traffic with
   `VARIAX_LIVE_EDIT_SEND_LOCKED` closed. The gated route
   `recall_request` → `start_edit_buffer_with` → `recall_saved` needs an
   exact synchronized image; it reads 35 current spans, sends PC through
   `read_unmodified` and reads 35 target spans to compare. A local model
   takes the working-buffer send route when permitted.
4. **Rust knob.** `variax::follow::decode_follow_event` →
   `Snapshot::receive` uses `SLOT_SETTLE` (300 ms),
   `EDITED_SLOT_SETTLE` (1 s) and `CONTROLLER_SETTLE` (250 ms).
   #398 follows a clean physical destination locally. With Live admitted,
   a settled dirty destination sends one `0x43` before selecting the slot.
   A physical PC never echoes a PC. A historical library cannot be treated
   as the coupled device bank.
5. **Match for the #388 target order and the baseline knob filters.**
   **Deviation for the baseline click path** (c), which can publish without
   sending. #388 tracks the single-PC click path, FIFO,
   failed-send behavior and its own closed switch. #398 covers the dirty
   physical replay path offline behind the closed Live switch.
   [Assigned click flow](https://github.com/guirossibrum/VariaxWorkbench/issues/388)

## PODxt Live actions

| ID and action | Line 6 Edit 3.06 and messages | Workbench at b7bb7ea2 and messages | Finding |
| --- | --- | --- | --- |
| P02. Follow knob, pedal, Tap, tuner, clip, FX recall and device Save | `L6SharcTonePatchManager.OnCC` → `L6SharcToneMIDITranscoder.DecodeCCParamChange` → `L6Editor.OnMIDIParamChange` updates local values. CC 64 is Tap, CC 69 > 63 is tuner on, CC 19 → `L6SharcToneEditor.OnFXSetup` → `MergeEditBuffer` reads `03 75`. `OnSysex` decodes wrapped CC and clip; save notice leads to `RequestDevicePatch` (`03 73` → `03 74`), then `OnMIDISave` refreshes and synchronizes the local copy. | `Follow` → `podxt::follow_window` / `follow_action` → `LivePanel::refresh_current_after_program` or snapshot update. Decodes passive events and refreshes on FX/PC; after tone/FX save it settles for 2.5 s before the addressed refresh. Ordered save coverage also invalidates affected recall-cache evidence. | **Deviation**. Passive CC/tuner/FX/clip recognition overlaps. (a) Ordered receive, gap detection, checked release. (c) Post-save wait, physical clean PC read and editor draft replay from P01 require explicit reconciliation with the original event flow. [#275 evidence](https://github.com/guirossibrum/VariaxWorkbench/issues/275) |
| P03. Amp, cab, mic, room, gate, compressor, EQ, Stomp, Mod, Delay, Reverb, Wah, Volume, block enables and position, NOTE, Tweak/pedal assignment, metadata | `L6Editor.OnControlChange` → `L6SharcToneEditor.OnParamChange` / `OnEQBandDragged` → `L6Editor.HandleParamChange` → `L6PatchManager.ChangeParam` → `L6SharcTonePatchManager.SendDeviceParamChange` → `L6SharcToneMIDITranscoder.EncodeParamChange`. Single CC, paired CC or SysEx by parameter. Amp model uses CC 12, with the Load Amp Defaults setting reflected in its mode; mic CC 70; Tweak CC 108; Mod speed and delay time have separate high/low values. Model pack, descriptor and NOTE changes update dependent controls. The Amp/Comp switch and DI toggle also dispatch here. Librarian metadata changes are local until transfer. | `PodxtEditor::edit_stage_value_with_ui` → `Editor::queue_stage_target` → `apply_staged_editor_buffer` / `edit_editor_buffer`. The live mapping reuses the typed `LiveControl`/ `Setting` messages and checks pack/slot and current state. Staged Apply, checked reads and Undo add `03 57`, `03 75` and pack queries to the mapped control writes. Offline edits change the file model only. | **Deviation** (c). Direct edit timing, Load Amp Defaults, dependency behavior and parameter/label gaps must be verified per supported model and pack; the wire table documents bounded differences, including mic ordinals. Staged Apply/Undo is additional behavior. [Parameter evidence](podxt-live-parameter-table.md) |
| P04. Linked Variax family/model and associated controls | `L6SharcToneEditor.SetupBottomPanel` → `SetCurrentVariaxFamily` / `UpdateVariaxPanel` selects the local panel. Electric Model and Tone follow `OnParamChange` → `L6SharcToneMIDITranscoder.EncodeParamChange` / `WrapVariaxMessage` as CC 120 and 121. Ordinary PODxt PC can recall a saved link. | The Stage and CLI select the original four panels locally. The electric controls change the playing buffer with one wrapped message per changed value behind the #392 owner-test switch. The file layout retains the stored family. Checked `LivePanel::recall` sends the PODxt PC to recall saved links. | **Match** on fake transport for the electric editor messages and picker scope. Physical Model and Tone behavior awaits the separate owner run. Acoustic and Bass have local panels and file controls. [#392 evidence](podxt-linked-variax-test-card.md) |
| P05. Tap and tuner | `L6SharcToneEditor.Tap` updates tempo and NOTE controls. Tuner uses `L6SharcToneEditor.OnAction`, `L6TunerDisplay` and `L6SharcToneDevice`. | The editor and CLI share the note/deviation polling and tuner cleanup. The approved Digital and Analog popup remains. | **Match** on fake transports for polling, manual mode control and an active session's device-off notice. Device-on auto-open has a closed switch. The remaining Tap behavior belongs with P03. [Tuner trace](#podxt-live-tuner-314) |
| P06. Send, Get, Merge and Swap edit buffer | `L6EditorApp.OnAction` → `L6Editor.SendEditBuffer` → `L6SharcTonePatchManager.SendDeviceEditBuffer`: `03 74 0A` with 160-byte tone. Get → `L6PatchManager.RequestEditBuffer` → `RequestDeviceEditBuffer` (`03 75` / `03 74`) and selects the response. `MergeEditBuffer` imports selected model data; Swap uses `CopyCurrentPatchToSwapPatch`, `CopySwapPatchToCurrentPatch` and `SwapCurrentPatch`. Copy to swap is local; applying it uses the editor's edit-buffer send path. | `LivePanel::refresh_current` → `queue_read` → `podxt::read_live` / `get_editor_buffer_tracking_reply`; verified reads add global/channel and pack checks and can reconcile live stage, draft and slot separately. `send_whole_tone` has backup/slot/current checks and read-back around the original `03 74` frame, behind `WHOLE_TONE_SEND_APPROVED`. Local swap uses `PodxtEditor::swap_tone_settings`; automatic hardware draft replay remains closed. | **Deviation**. (a) Open, identity, reply framing/ownership and release. (c) Workflow, extra probes, backup-only admission for resend, and parity of applying a swap/get/merge locally versus to the device need owner review. [Whole-tone evidence](podxt-store-test-card.md) |
| P07. Save current patch, Write selected/Sync, Revert, save/discard choices | `L6Librarian.actionPerformed` → `L6EditorApp.SyncDevice` → `L6PatchManager.Synchronize_Write` / `Synchronize_Read`. Flagged or modified items are processed in topology order. Writes send one `03 71` per slot and one `03 72` for the block, then wait for `03 50`/ `03 51`. Revert reads selected slots using `03 73`/ `03 74`. The shipped Sync dialog shows the modified-item checklist. | The Locker and its CLI use the one-block editor worker and addressed revert. Get Bundle and Save selected export from the staged image. Backup Device reads a separate bundle. The verified backup is admitted locally. | **Match** for the offline message sequences, selected/all targets and current-patch reselection verified in #394. Store switches remain closed. [Store evidence](podxt-store-test-card.md) · [Locker evidence](podxt-tone-locker-test-card.md) |
| P08. Targeted Get and Send, Save Amp and FX setups, and Librarian setup apply | `L6SharcToneEditor.GetSendCurrentPatch`, `SaveAsAmpSetup`, `SaveAsFXSetup` and `OnSetCurrentPatch`. Targeted Get and Send use Tone slots. Amp save can commit immediately after confirmation. FX save stages for Sync. The Librarian applies the selected setup parameters to the working buffer. | The GUI and CLI share the transfer planners and use the same gated workers. Librarian partial apply keeps the current patch and uploads one working-buffer frame. | **Match** for the offline subsets, staging and send sequences verified in #395 and #406. Owner runs remain pending. [Targeted transfers](#podxt-targeted-patch-transfers-and-setup-saves-395) · [Librarian setup apply](#podxt-librarian-setup-apply-and-device-image-406) |
| P09. Randomize, Mutate and EQ reset | `L6SharcToneEditor.OnAction` → `L6Editor.RandomizeCurrentPatch` or per-value mutation → `SendEditBuffer` when connected; `03 74` for a whole send. EQ resets use `SetDisplayedParam` and `UpdateEQ` with the parameter path. | EQ edits/reset flow through `PodxtEditor`, including its reset prompt, then local or staged writes. No equivalent Randomize/Mutate editor action located. | **Missing** (c) for Randomize/Mutate, **Deviation** (c) for the EQ reset prompt and live dispatch (P03). |
| P10. Startup, Refresh, Get one item and Get bundle | `L6PODxtDevice.OnInit` → `UpdateInstalledPacks`. `L6EditorApp.RefreshDevice` → `L6PatchManager.RefreshBundle` → `L6SharcTonePatchManager.RequestDeviceBank` / `RequestPatch`. PODxt Live has 128 tones, 107 amp setups and 64 FX setups. On the first refresh after configuration, `L6SharcToneEditor.OnPostRefresh` queries the program and edited state and imports model data from `RequestEditBuffer` only if edited. `L6PatchManager.RequestBundle` requests all banks with no post-refresh probes. | [#397](https://github.com/guirossibrum/VariaxWorkbench/issues/397) routes initial and manual Refresh through `LivePanel` → `podxt::read_live_tracking_reply`. The pack probe precedes the 299 addressed reads. The first refresh queries 17, then 28 if the program reply identifies a channel. A missing edited-state reply selects the saved tone. Only a reported edit requests the working buffer and creates an unsynchronized copy while keeping the addressed image. Locker Backup Device reads the addressed bundle without those probes. Get Bundle saves the local image. | **Match** in the scripted refresh, selection and import sequences. (a) Attachment, framing, ownership, checked release and late-reply isolation. (b) #310 session reuse and presentation, #384 linked-guitar sequencing and #306 bounded same-address silence recovery. Native verification is pending on the [owner card](podxt-live-reads-test-card.md#397-initial-and-manual-refresh). |

## Variax 300/600 actions

| ID and action | Variax Workbench 1.75 and messages | Workbench at b7bb7ea2 and messages | Finding |
| --- | --- | --- | --- |
| V02. Follow preset and physical knobs, show clip and overload notices | `L6VariaxPatchManager.OnPC`, `_OnCC` and `OnSysex` filter selector and controller input. `L6VariaxMIDITranscoder.DecodeCCParamChange` maps CC 79 to tone and CC 84 to `L6VariaxDevice.HandleTuningOverride`. `L6VariaxEditor.OnParamChange` and `IsSyncClearedByParamChange` apply MIDI tone only when the preset saves it. `OnClipIndicator` gives a 200 ms pulse and `OnDSPOverload` opens an alert. `L6VariaxDevice.HandleMIDIQueueOverflow` logs to diagnostics. | `Snapshot::receive` and `follow_tone_position` show observed values and apply saved tone without echoing CC 79. Clip has its own 200 ms indicator, DSP overload is acknowledged once, and overflow is diagnostic. The observed CC 7 volume and read-only CC 84 label follow the #275 scope. | **Match** for the ordinary status and saved-tone behavior offline (#400). #398 covers dirty-slot replay and preserves the V01 settle windows. Native acceptance and physical notice coverage remain under [#275](https://github.com/guirossibrum/VariaxWorkbench/issues/275). |
| V03. Body and pickup selectors, pickup position/angle/level/wiring, pot/cap/taper, tone position, tuning enable and offsets, twelve-string shift/detune/mix/link/reset | `L6VariaxEditor.OnParamChange`, `ShiftTuning`, `SetAllStringShift` / `SetAllStringDetune` / `SetAllStringMix` → `L6Editor.HandleParamChange` → `L6VariaxPatchManager.SendDeviceParamChange` → `L6VariaxMIDITranscoder.EncodeParamChange`. Tone knob position uses CC 79. Other model edits generate `0x3B` differences or `0x43` full loads. Alternate-tuning transitions can send a muted difference then an unmuted full program. The original does not wait for the diff acknowledgement or read the program back. | The typed controls submit each changed sample in order. Tone position emits CC 79. Program edits use `0x3B`, tuning transitions use the muted difference followed by `0x43`, and whole-model auditions use `0x43`. The editor uses the same send-only family procedures as the CLI. | **Match** for the offline program-message sequences and Follow filters (#398). (a) The USB worker serializes sends and performs bridge setup and checked release. The first-test switch remains closed. [Control inventory](#variax-live-control-dispatch-398) |
| V04. Send / Get edit buffer | `L6EditorApp.OnAction` → `L6Editor.SendEditBuffer` → `L6VariaxPatchManager.SendDeviceEditBuffer` → `EncodePatch`: one `0x43`. Get calls `L6PatchManager.RequestEditBuffer` → `RequestDeviceEditBuffer` → `RequestDevicePatch` with no destination: two 32-word `0x3C` requests at 851 and 883 (2.5 s per wait) and loads returned settings. | `VariaxEditor::edit_buffer_actions` routes manual Send to one `0x43` behind its own closed switch. Get uses two metadata requests and preserves access to the library. | **Match** for Send and the #405 Get wire exchange in fake sessions. (a) Bridge setup and checked release. Later Get adoption is covered separately. [#245](https://github.com/guirossibrum/VariaxWorkbench/issues/245) |
| V05. Write selected, Sync modified, Read unmodified selected and Revert | `L6Librarian.actionPerformed` → `L6EditorApp.SyncDevice` → `L6PatchManager.Synchronize_Write`/ `Synchronize_Read`. Single/flagged or modified targets follow the same iterator. The family block uses `0x4C 01/00`; write uses `SendDevicePatch`: `0x43`, 100 ms, `0x61` at flash index, one wait for `0x71`. Revert uses `RequestDevicePatch`: PC then two metadata `0x3C` requests. `OnPostDeviceTask` can send PC or the unsynchronized buffer on completion. | `VariaxEditor::sync_dialog` lists every modified item with an independent selection. Single and batch confirmations use `sync_with_playback`. It opens one DSP block, reads models by PC and two metadata requests, and uses the #405 single-wait, ACK-only model store. The #399 post-task playback switch awaits owner testing. Writes require their existing switches and restore images. | **Offline match** for selected and batch dispatch, metadata-only revert, DSP block and store ordering. Native Write to device, Sync and post-task playback remain pending. [Owner test card](../src/families/variax/editor/device-sync-test-card.md) |
| V06. Rename bank, write bank name, revert bank name | `L6PatchTree.RenameSelected` → `ValidateRename` flags the name independently. `L6PatchManager.Synchronize` processes bank attributes before models. `L6VariaxPatchManager.SendBankName`: PC to first position, 200 ms, `0x6C` + 18 ASCII bytes, 700 ms, no ACK. `RequestBankName`: PC, 200 ms, `0x6D` request/reply. | A bank rename has its own pending marker and Sync row. Selected or batch revert addresses the bank with PC, waits 200 ms and requests `0x6D` before processing that bank’s selected models. File save and close use document persistence. The original `0x6C` sequence has a separate closed switch. | **Offline match** for independent selection, ordering, read sequence and close/save behavior. Bank-name storage awaits backup, recovery and native acceptance. [Device acceptance requirements](../src/families/variax/editor/bank-name-sync-design.md#device-acceptance-boundary) |
| V07. Startup / Refresh / Read a bank or full library / Save Backup Bundle | `L6EditorApp.RefreshDevice` / `BackupDevice` → `L6PatchManager.RefreshBundle` / `RequestBundle` → `L6VariaxPatchManager.RequestDeviceBank` → preset PC + two `0x3C` blocks each, bank selection + `0x6D` for each of 12 names, bulk DSP handling on Refresh, and post-task `SendEditBufferOrPC` where called. Save writes the result to a bundle file. | `VariaxEditor::start_connection_sync` / `start_refresh` → `read_sweep_exchange` → `variax::backup::refresh_library`: 60 slots, 12 names, initial metadata, starting selection matching/verification and conditional return. DSP stays active. `read_full_library` in Device Check is an extended backup path, with 35-span full programs and manifests. | **Deviation**. (a) Identity, bridge/session on-off, checked driver release and serialization on the shared route. (b) Startup Home/progress, reconnect and retained library policy (#310). (c) Review the original bulk DSP pair, timeout and post-task playback versus verified return, and parity of the native backup-bundle action. Metadata and full-program backups have different purposes. [#207 baseline](https://github.com/guirossibrum/VariaxWorkbench/issues/207) · [Sweep evidence](first-connection-cache.md) |
| V08. String Volume Setup, sliders, OK and Cancel | `L6VariaxStringVolumeDialog.Show` → `L6VariaxDevice.GetStringVolumes` (`0x57`). `StringVolSlider.stateChanged` → `SendVolumes` → `SetStringVolumes` (`0x54`), including changes during initialization. Cancel re-encodes the original fractions. OK calls `WriteStringVolumes` (`0x56`). The Piezo branch calls `SetDSPEnabled` (`0x4C`) from a checkbox omitted from both shipped layouts. | GUI and CLI use `string_levels::with_editor_dialog` with one initial read, ordered six-word updates, and one Cancel restore or OK store before checked release. Owner-test RAM evidence uses `with_temporary_edit`. | **Match** for the exposed actions on fake transports. First owner test and flash persistence remain pending. Hidden Piezo is post-1.0. [String-level API](variax-string-levels.md) |
| V09. Managed tuning presets and Pickup Presets | `L6VariaxEditor.ShowTuningPresetDialog`, `LoadTuningPresets` and `SaveTuningPresets` manage tunings. `ShowPickupPresetDialog` and `PickupPresetDialog.OnAction` offer the selected body's Bridge, Middle and Neck positions when present. Pickup 1 starts at the first choice and pickup 2 at the last. OK sets the bounded angle first, then sets the bounded position and sends the combined live edit when connected. Cancel makes no edit. | `tuning_presets_dialog` keeps managed tunings and #241's tuning-off presentation. `open_pickup_positions` and `Position::apply` implement the body presets for desktop and CLI. Local placement changes the selected pickup's position and angle together. Live audition uses the existing closed automatic edit path. | **Match** for the exposed pickup presets and local tuning intent. Named pickup-setup persistence was unreachable in the shipped editor. [#400](https://github.com/guirossibrum/VariaxWorkbench/issues/400) · [#241](https://github.com/guirossibrum/VariaxWorkbench/issues/241) |
| V10. Reload coefficient definitions and DSP diagnostics | `L6VariaxEditor.OnAction` has an unbound definition-reload branch. `OnDSPUsageUpdate` needs a meter that `OnInit` only constructs under a disabled flag. `OnTuningOverride` calls `UpdateTuningPanel`, which uses override to disable editing only for Tyler. | Ordinary clip and overload match V02. The owner-requested #275 read-only tuning status remains. | Hidden reload and DSP polling, and the Tyler override workflow, are outside the 300/600 release parity scope. |
| V11. Get from / Send to a position or bank in the editor | `L6VariaxEditor.OnAction` opens the position/bank menu → `OnStructuredPopupMenuSelect` → `L6PatchManager.SetCurrentPatchData` or `SetPatchData`. Get copies from the selected in-memory position/bank. Send copies to a selected position/bank, marks changed data, and can update the currently playing buffer with `0x43`. A stored write uses the separate V05 action. | `VariaxEditor::slot_file_actions`, `place_open_file`, `model_transfer_actions` and `bank_transfer_actions` use local file or clipboard/swap steps, with `live_paste_completed` for admitted current-slot audition. | **Deviation** (c) for the original direct position/bank picker, copying direction, scope, confirmation and active-buffer behavior. This is distinct from V04's Get from the physical guitar and V05's store. |
| V12. Front pickup, automatic pickup-control selection, model text and About the model | `L6VariaxEditor.OnAction` / `OnParamChange` route to `PickupToFront` and `UpdateControlValuesFromPickupModels`. Enabling Auto-select applies defaults immediately. While selected, changing either pickup model reapplies them using both model IDs. `OnPreferencesLoaded` defaults the preference to true and `OnEditorDestroyed` persists it. `OnMetaDataModified` updates text. | `front_control`, `set_auto_select_controls`, `select_pickup_model`, `model_details` and `metadata_field` provide those actions. Auto-select preserves the taper and saved tone position, replaces capacitance when applying defaults, and uses the existing closed audition path. The desktop stores the preference when switched. | **Match** for the selection triggers and default values offline (#400). File persistence uses the desktop's existing preference storage. Original live gesture and send timing remain in V03. |

## Shared file, librarian and lifecycle actions

| ID and action | Original call chain and messages | Workbench call chain and messages | Finding |
| --- | --- | --- | --- |
| S01. Open, Edit, Load, Preview, shell file-open, drag a tone/model onto the editor | `L6EditorApp.OnAction` / `OnOpenFileFromShell` → `LoadFile` → `L6Librarian.OpenFile` / `EditFile` / `OpenPatch` → `OnLoadFilePatch` / `OnLoadDevicePatch` → `L6Editor.SetCurrentPatch` and `AskSave`. Local file reading itself has no device messages. Opening a selected file tone/model while connected can audition the edit buffer (P06/V04). `L6BundleBrowser.Edit` and `Preview` pass different choices to the librarian. | `Workbench::request_editor_open` → `PodxtEditor::open_dialog` / `request_stage_document_logged` or `VariaxEditor::open_dialog` / `adopt_opened_document`. PODxt Locker previews and opens a file-stage copy. Variax opens a file separately from its parked library; `place_open_file` is the explicit local library action. | **Deviation**. (a) Native picker and shell file integration. (b) Variax same-tab Open and separate place-in-slot are owner decisions under #241. (c) Compare connected audition, preview and incompatible-file/conversion prompts to the original, preserving first-test send locks. [#241](https://github.com/guirossibrum/VariaxWorkbench/issues/241) |
| S02. Save, Save As, Save selected (export), and Save modified to file | `L6EditorApp.OnAction` / `OnEditorSaveChangesToCurrentPatch` → `L6Librarian.SaveCurrentPatch` / `SaveSelectedPatches` → file writer, with `MaybeAskRenameFileToMatchPatch` where applicable. `SaveBundle` serializes the organized library. Local. | `Workbench::request_editor_save` → `VariaxEditor::save_file` / `save_dialog` / `save_slot_model`, or PODxt copy handling via `logged_pod_copy` / `write_logged_pod_copy_outcome` and Locker export. Save As makes new copies. Variax tracks file dirtiness separately from guitar changes. Local. | **Deviation**. (b) #241 and AGENTS.md approve atomic replacement of eligible opened/created files and non-overwriting copies. (c) Compare original file/name prompts, selection-based and batch modified exports, and PODxt Save versus Save Copy. [#241](https://github.com/guirossibrum/VariaxWorkbench/issues/241) |
| S03. New tone/model, fixed bundle, empty collection and folder | `L6EditorApp.OnAction` → `NewPatch`, `CreateDefaultBundle` / `ShowBundleBrowser` or `L6BundleBrowser.NewFolder`. New file/container and structure actions are local; audition of a new current patch follows P06/V04. | `VariaxEditor::new_file_menu` and `PodxtEditor::open_created_document` create the supported model/tone and container forms; file/container operations use their family writers. Folder/entry membership support is partial. Local. | **Match** for creating a supported tone/model, bundle and collection. **Deviation** (c) for collection editing scope, original defaults, and when a new current patch is made audible (S01/S06). [File forms](preset-files.md) · [PODxt forms](pod-presets.md) |
| S04. Copy/Paste current patch, current → swap, swap → current, exchange | `L6EditorApp.OnAction` → `L6Editor.CopyCurrentPatchToClipboard`, `PasteClipboardToCurrentPatch`, `CopyCurrentPatchToSwapPatch`, `CopySwapPatchToCurrentPatch` or `SwapCurrentPatch`. Copy is local. Application uses `L6PatchManager.SetCurrentPatchData`, updates synchronization/controls and can send a working buffer to the connected device. No stored-slot write. | `PodxtEditor::swap_tone_settings` exchanges local tone settings; tone copies are available in Locker. `VariaxEditor::model_transfer_actions` → `copy_slot_buffer` / `stage_slot_transfer` → `slot_transfer_dialog` changes local data and can call `live_paste_completed` for the admitted current slot. | **Deviation**. (b) Variax owner-approved Edit→Copy→Paste→Read unmodified/Write sequence (#205). (c) Verify separate clipboard/swap commands, prompt, copied fields, metadata, and working-buffer audition for both editors. [#205 owner workflow](https://github.com/guirossibrum/VariaxWorkbench/issues/205#issuecomment-7153792364) |
| S05. Librarian copy/paste, rename tone/model, move/swap bank, Send selected and Send bundle | `L6Librarian.actionPerformed` uses `L6Clipboard`, `L6PatchTree.RenameSelected`, `LoadSelectedFileIntoDevice` / `LoadSelectedBundleBrowserPatchIntoDevice`, or `TrySendBundle` → `SendBundle`. `L6PatchTree.ProcessDrop` → `DropPatch`/ `DropBank` for tree operations. Local copy/rename/staging changes sync flags; changing the playing entry can route through `SetPatchData`; confirmed Sync uses P07/V05. Family can restrict renaming device banks (V06 for Variax; Sharc `SendDeviceBankAttributes` provides no equivalent name write). | PODxt Locker `show` → `finish_drag` / live Locker `show`, stages entries and names and offers file/device copies, preview, revert and queue-to-Sync. Variax `bank_transfer_actions`, `slot_transfer_dialog`, `place_open_file` and `stage_slot_replacement` offer local slot workflows. Stored operations use P07/V05; some multi-target transfers lack equivalents. | **Deviation** (c) for multi-selection, current-tone audition during bundle replacement and device/library transfer semantics. Local rename and staged copies exist; V06 covers independent Variax bank-name Sync. [Locker evidence](podxt-tone-locker-test-card.md) |
| S06. Browse/export a library, tree operations, file home and windows | `L6EditorApp.ShowLibrary` → `L6Librarian.ShowBundleBrowser` → `L6BundleBrowser.Edit`, `Preview`, `NewFolder`, `Rename`, `Delete`, `Unlock`, `Save`, `MoveToFrame`, `AskClose`. `L6PatchTree.CreateTransferable` / `SaveObjectToFile` export a dragged selection. `SaveSelectedToBundleBrowser` transfers selected device entries from the local image. `L6Librarian.GoToHomeDir` and its file manager perform navigation, creation and deletion. Local unless audition/Sync is chosen. | PODxt `LivePanel::show_locker` and Locker `show` / `refresh_files` / `saved_library` provide a floating window, previews, file copies and supported library containers. Variax `load_initial_library` / `open_download` / `return_to_library` and slot/file commands provide a different library organization. Shared file operations support only subsets of the original tree operations. | **Deviation** and **Missing** (c) for full collection/folder, attached/detached browser, file home, fixed/unlocked library editing, multi-item export and close semantics. (a) OS file opener and window integration may differ. [PODxt remaining scope](roadmap.md) |
| S07. Save/Export HTML, backup-bundle import and export | `L6EditorApp.OnAction` → `L6BundleHTMLExport.ShowExportHTMLDlg` → `ExportHTML`, or `L6Librarian.SaveBundle` / `OpenFile` with bundle formats. HTML and reopening/exporting a downloaded image are local. Device download in P10/V07 is separate. | `VariaxEditor::html_export_button`, `choose_library_backup` → `adopt_imported_library`; PODxt `show_locker` / `backup_bundle` and file export in `PodxtEditor`. Rust writes native formats and can import Workbench's manifest-backed backups. Local. | **Match** for local HTML list export and supported native file forms. **Deviation** (c) for original scope/columns and device-library export/replace choices where output or workflow differs. Manifest-backed import is additional functionality, subject to the after-1.0 decision below. [Variax file forms](preset-files.md) · [PODxt compatibility evidence](podxt-tone-locker-test-card.md) |
| S08. AskSave on change of patch/file, close editor/browser, Quit | `L6Editor.SetCurrentPatch` / `L6EditorApp.Quit` → `L6Editor.AskSave` → Yes/No/Cancel, Yes uses `OnEditorSaveChangesToCurrentPatch`. Cancel can re-send the current edit buffer on the patch-change path (P01/V01). Quit warns separately for unsynchronized device entries, calls `L6BundleBrowser.AskClose` on open browsers, then `Shutdown` releases the device. Save/discard prompts do not store a preset. Variax link close can send DSP on and disable relay via `L6VariaxDevice.OnClose`. | `Workbench::advance_close` collects every dirty tab, invokes family `close_prompt` and gates discards until decisions are complete, then `begin_close_release` / `poll_close_release`. `VariaxEditor::unsaved_controls` and `PodxtEditor::stage_document_prompt` handle file replacement; `pod_quit_dialog` includes live drafts/Locker. Decisions do not store. Link shutdown has checked cleanup. | **Deviation**. (a) Checked release and driver cleanup. (b) #342 approves a shared multi-tab Quit/close flow and preserving all drafts on Cancel. (c) Audit `AskSave` on non-Quit transitions, including cancelled live selection, failed save, and independent browser close where S06 applies. [Owner close scope](https://github.com/guirossibrum/VariaxWorkbench/issues/342) |
| S09. Configure MIDI/device, refresh connection, preferences, window/show/hide and Help | `L6EditorApp.OnAction` → `ShowConfigureAndRefresh`, `ShowPreferences`, `ShowEditor`, `ShowLibrary`, `ShowHelp`, `ShowHelpOnline`, `ShowAboutDialog`, `ShowTipOfTheDayDialog`; librarian Configure/Reconnect routes to the app. Picker/Help/preferences are local; configuration can reconnect then refresh using P10/V07. | `Workbench` detection/connection inventory takes over link selection, release/retry and startup. `refresh_guitar` re-verifies the selected attachment. Family preferences and Help exist with Rust-native routing; individual original defaults and commands need corroboration. | **Deviation**. (a) Native connection settings, OS windows, pickers and Help-link opening. (b) #310 startup and hotplug presentation. (c) Inventory original editing preferences, window/browser toggles with workflow impact, contextual help and Tips; preserve applicable defaults or get a disposition. [#403 inventory and disposition](original-editor-preferences.md) |
| S10. Search/download/upload CustomTone, Submit, update links and Run Line 6 Monkey | `L6EditorApp.OnAction` → `ShowToneTransfer`, `UploadCurrentTone`, `LoadPatchFromURL`, `OnLoadCustomTonePatch` / `OnLoadCustomToneBundle`, or `RunL6Monkey` and the software updates link. `L6SharcToneEditor.OnAction` → `NotifyHandlerOfSubmit` also routes to the online workflow. Local or network/external launcher until a downloaded patch is opened/auditioned. The editor delegates maintenance to the separate utility. | `Workbench::request_editor_open` handles compatible local downloads; offline firmware inspection and help links are separate. There is no integrated CustomTone account/search/submit path or Monkey launcher. Availability depends on the original `IsCustomToneEnabled` device branch. No editor firmware install path. | **Missing** (c) for the original online and handoff actions, subject to owner disposition about legacy services and unsupported tools. Firmware installation/reset remains outside product scope by owner rule. The draft asks about an equivalent user outcome while sustaining offline normal operation. |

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

The original calls the parameter sender in the action handler. The Linux
USB editor submits each changed sample immediately to its worker, keeping
the samples in order under the rig lease. The attachment-scoped link still
performs its identity check, bridge/session setup and checked release.
The previous 120 ms editor debounce and gesture coalescing are gone.
The original and the ordinary Rust editor send without a difference ACK
wait or program read-back. Explicit verification remains in its owner
procedures. A synchronized recalled slot supplies the rendered difference
baseline, and a whole-model audition establishes the first baseline when
the working buffer has no known program.

`PCFilterThread.OnPC` and `DoPC` keep the last physical program and
settle for 300 ms on a synchronized destination or 1 s on an unsynchronized
one. `L6VariaxPatchManager._OnCC` filters tone and volume through 250 ms
after the change. GUI and CLI share the send procedures. The CLI checks
one submitted draft at a time through the existing typed command.

## PODxt Live tuner (#314)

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
  off ends an active session without echo. The Follow indicator remains
  passive until the closed device-on auto-open path has its owner test.
  The approved popup presents the received pair in both views and
  preserves checked cleanup feedback for X/Escape. Rig Check keeps its
  own deadline and explicit off cleanup.

## Editor backups and read-backs (#405)

The table records the changes after the audit baseline. Transport identity,
checked release and the rig lease apply to both families. G6/G7 local
backup admission and the separately approved restore procedures still
apply. The checked owner test paths have their own read-back procedures.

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

### Remaining routes

- **#397 and related recall work:** PODxt startup follows
  `L6EditorApp.RefreshDevice` → `L6PatchManager.RefreshBundle` →
  `L6SharcTonePatchManager.RequestDeviceBank`, then
  `L6SharcToneEditor.OnPostRefresh` queries globals 17/28 and requests the
  edit buffer when edited. Pack discovery follows `L6PODxtDevice.OnInit` →
  `UpdateInstalledPacks`. The original synchronized preset click follows
  `L6Editor.SetCurrentPatch` → `L6PatchManager.SendEditBufferOrPC` →
  `L6SharcTonePatchManager.ChangeDeviceProgram`. The checked recall fallback
  still adds the probes described in P01.
- **Variax Get, library tasks and playback (#399):** The desktop and
  CLI routes share the read and playback procedures described below.
  The first owner tests remain pending.

- **Other active lanes:** #393 owns PODxt Get/Merge/Send/Swap via
  `L6EditorApp.OnAction` and `L6PatchManager.RequestEditBuffer` or
  `SendEditBuffer`. #391 owns PODxt direct stage-control writes via
  `L6Editor.HandleParamChange` → `L6PatchManager.ChangeParam` →
  `L6SharcTonePatchManager.SendDeviceParamChange`. #390 owns Follow
  and notification refreshes from `L6SharcTonePatchManager.OnCC` and
  `OnSysex`. #401 owns the original `L6Editor.AskSave` transitions.

### Global string levels (#206, V08)

`L6VariaxStringVolumeDialog.Show`, `SendVolumes` and `OnAction` use
one starting RAM read and no further RAM queries during preview or
completion. The editor and ordinary CLI keep the starting levels in
memory. The owner-test command retains the separate verified RAM
backup, preview read-back and pre-store comparator.

## Variax librarian task evidence (#399)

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
| Get Edit Buffer | `L6EditorApp.OnAction` → `L6PatchManager.RequestEditBuffer` → `L6VariaxPatchManager.RequestDeviceEditBuffer` → `RequestDevicePatch`. No PC and no DSP switch. Two 32-word `0x3C` reads at 851 and 883. Each wait is 2.5 seconds and starts again after an unrelated SysEx. A metadata timeout throws. `L6Editor.SetCurrentPatch` then calls `AskSave`. Acceptance adopts a standalone working model and sends one `0x43`. Cancel keeps the prior model and can resend that buffer. Desktop reads before prompting. CLI `--edit-buffer` captures to a file and `--adopt-edit-buffer` selects the additionally gated playback. |
| RequestDeviceBank | `L6VariaxPatchManager.RequestDeviceBank` reads five slots in bank order. Each `RequestDevicePatch` sends a PC followed by the same two metadata requests. `RequestBankName(-1)` sends one `0x6D` with the fifth slot still selected. It starts a new one-second wait after each unrelated SysEx. Silence gives a null name, represented by a blank BINF field. The 200 ms PC-to-name delay belongs to `RequestBankName(bank)`, used by `RequestDeviceBankAttributes`. |
| Refresh | `L6EditorApp.RefreshDevice` → `L6PatchManager.RefreshBundle` sends DSP bypass `0x4C 01`, reads 12 banks, and sends DSP enable `0x4C 00` on normal completion. `L6VariaxDevice` enables `needs_eb_after_refresh`. `L6EditorApp.RecallPatchAfterRefresh` first sends the working buffer, then `L6EditorApp.DeviceTask.Task` calls `L6VariaxPatchManager.OnPostDeviceTask` → `L6PatchManager.SendEditBufferOrPC`. Restored sync flags cause a PC when the current model has a device position. An unpositioned working model is uploaded again. |
| Save Backup Bundle | `L6EditorApp.BackupDeviceTask.PreTask` chooses the file before the sweep. `DoTask` → `L6PatchManager.RequestBundle` reads the same 12 banks with DSP active, then `ResetBundleAuthor` and `L6IFFUtils.SaveFile` write the fixed native bundle before post-task playback. `L6VariaxWorkbenchApp` sets the default bundle extension to `.vwb`. `L6Bundle.WriteIFFContainer` and `L6PatchBank.WriteIFFContainer` define the fixed bundle and bank fields. The file contains model settings. G5 full-program backup remains a separate procedure. Rust saves atomically to a new path. |
| Write, Sync and Read unmodified | `L6EditorApp.SyncDeviceTask.DoTask` → `L6PatchManager.Synchronize_Write` or `Synchronize_Read`. For a write and a positioned current entry it calls `SetCurrentPatch` after the batch. `L6EditorApp.DeviceTask.Task` then calls `OnPostDeviceTask` after a non-throwing, non-cancelled task. A synchronized position uses one PC per playback. An unsynchronized or unpositioned model uses `0x43`. A thrown read error or silent store ACK stops post-task playback. #205 retains its own first-test admission. |
| Stop or timeout | `RequestDeviceBank` checks Stop after a complete metadata pair. A mid-bank stop returns a null bank. `RefreshBundle` accesses this bank before its outer Stop check and exits with an exception. A stop after a completed bank takes its name-based PC branch, using the last matching model or PC 55 when no name matched. The subsequent refresh callback can upload the working buffer, while `DeviceTask.Task` skips post-task playback. These exits skip the normal DSP-enable command. `L6VariaxDevice.OnClose` enables DSP on original device close. After Stop, `RequestBundle` keeps prior completed banks and still visits the first slot of each remaining bank. `L6IFFParser.WriteObject` skips null banks. The Rust save reports the resulting partial bundle. |

The existing desktop startup queue and download publication remain in place
for #384 and #310. Until owner acceptance, the existing checked download uses
its admitted pre-sweep metadata and verified return. The parity task uses
the current editor model and slot state for playback, with no extra metadata
or verification probes in the original task. USB attachment verification, the
rig lease and checked release are shared transport requirements. The new task
switches are closed.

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

Line 6 Edit 3.06 exposes all four commands in
`L6SharcToneEditor.OnInit`. Its PODxt Live constructor branch leaves the
Flex III/HD147 restriction off, so FX Setup is available. The adjacent
Randomize/Mutate option is disabled in this build.

| Action | Original sequence | Offline Workbench scope |
| --- | --- | --- |
| Get current patch from | `GetSendDialog` lists the Tone bank. `L6SharcToneEditor.GetSendCurrentPatch` → `L6PatchManager.SetCurrentPatchData` copies models from the in-memory slot, retains current name/metadata, marks dirty/unsynchronized, then sends the edit buffer. A same-object selection is a no-op. A send exception leaves the local edit in place. | Uses the staged-aware cached Tone and the shared model-copy operation. One `03 74 0A` frame follows checked identity, with a separate closed switch. |
| Send current patch to | `GetSendDialog` lists the Tone bank. `GetSendCurrentPatch` → `L6PatchManager.SetPatchData` → `L6Patch.CopyFrom` copies the patch and marks the destination unsynchronized. The selected attached patch is the same object and returns early. Other selections stage for Sync. | Stages the full destination document in the Locker, including its name and file metadata (#406). |
| Save Amp Setup | `L6SharcToneEditor.SaveAsAmpSetup` → `L6ParamMap.GetModelIndex` selects the current amp model's fixed slot. Declining Overwrite cancels. Accepting Overwrite copies all models, retains the destination name and marks it unsynchronized. A second Yes requests `L6PatchManager.SendPatch`. | Declining Write keeps the local draft. Immediate Write verifies the local backup and uses one addressed `03 71`, one `03 72` and the `03 50` / `03 51` result through `store_editor_tone`. On missing or negative ACK, the slot remains staged and its flash state is unknown. The separate flash switch is closed. |
| Save FX Setup | `L6SharcToneEditor.FXSetupSaveDialog.OnButton` selects an FX slot and uses the existing name if the entered name is empty. `SaveAsFXSetup` copies all models and marks the renamed slot unsynchronized. | Local setup draft for Sync. Cancel sends nothing. |

## PODxt Librarian setup apply and device image (#406)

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
entries. The original can also audition the currently positioned tone
while replacing the bundle. That audition is outside the #406 marking
change.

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
- Native route availability is a class (a) difference. At the baseline,
  `LiveEdit::new` and the Variax Sync dispatcher wire the native
  `procedure_device` editor Get/Send and store/revert on Linux. Variax
  startup refresh and passive Follow have their own route capabilities.
  Native route coverage and functional sequencing are separate acceptance
  criteria. [Platform boundaries](product-vision.md#platform-and-device-boundaries)
- Debug MIDI/console commands in `L6EditorApp.OnAction` are development
  facilities. Workbench provides redacted session diagnostics. The audit
  does not compare debug consoles as editor functionality.
- This is a source-level action inventory. Parameter rows share a dispatch
  chain and point to the per-control evidence. Pack/model-dependent domains,
  service availability, and called native code need additional evidence
  where flagged. The tags do not unlock a hardware gate or a per-path
  switch. Original behavior, program checksums and GUI flow can be exercised
  offline before any owner-run verification.
- G5 backup, the recorded coefficient decision, the separately approved
  restore procedure, and path-specific owner-run acceptance still apply.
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
  outcomes, subject to an owner decision about S10.
