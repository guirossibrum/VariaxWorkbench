# Draft issue texts for the release 1.0 parity gaps

Each heading in **New issues** is a proposed title. The text beneath it is the
issue body. **Existing issues** contains draft additions for the owner to
use on canonical issues. The [audit](../../original-parity-audit.md) defines the
row IDs, source baseline and owner exceptions. These drafts request
review under #389. Device work requires the project gates, CLI parity,
and fake-transport tests. Record hardware evidence separately.

## New issues

### Follow PODxt Live pedal, save and edit notifications like Line 6 Edit

Parity audit P01/P02. Use `L6SharcTonePatchManager.OnPC`, `OnCC`,
`OnSysex`, `L6Editor.OnMIDIPatchChange`, `L6SharcToneEditor.OnMIDISave`
and `OnFXSetup` as reference. The current Follow path rereads the playing
buffer after physical selection and delays addressed save refresh by 2.5 s.
Align clean PC, save, and FX setup playback followed by screen updates. Keep
the #386 click work separate.

Acceptance

- Trace normal CC, rapid PC, Tap, tuner, clip, FX recall and stored-save
  events. Compare resulting local/unsynchronized state and per-event traffic
  to the reference. A physical PC is never echoed.
- Confirm which events actually need request traffic. Resolve the extra
  clean PC read and post-save delay while preserving ordered receive,
  coverage invalidation and late-reply isolation.
- Match dirty-channel reapplication with `SendEditBufferOrPC` in fake
  tests. Track hardware verification for live replay separately.

### Match PODxt direct editing, tempo and model-dependent control behavior

Parity audit P03/P05 and P09 EQ. Match `L6Editor.OnControlChange` /
`HandleParamChange`, `L6SharcToneEditor.OnParamChange`, `Tap` and
`OnEQBandDragged`, and `L6SharcToneMIDITranscoder.EncodeParamChange`.
Use the pinned parameter table to close supported-domain and dispatch
gaps, including Load Amp Defaults, NOTE and mic ordinals. Preserve the
approved #314 tuner popup.

Acceptance

- For every supported model and pack, compare labels, ranges, defaults,
  dependent values and emitted messages for Amp/Cab/Mic/A.I.R., dynamics,
  EQ, Stomp/Mod/Delay/Reverb, Wah/Volume, routing/enable and pedal settings.
- Match the original drag, keyboard, Tap and NOTE dispatch cadence and EQ
  reset behavior on fake transport. Resolve extra prompts and extra
  per-gesture reads or seek the owner's explicit disposition.
- Keep staged multi-control Apply/Undo out of the ordinary 1.0 flow unless the
  owner approves it separately. Sync and whole-buffer sends have their own
  scope.

### Restore live linked Variax controls in the PODxt editor

Parity audit P04. Match `L6SharcToneEditor.SetCurrentVariaxFamily` and
`UpdateVariaxPanel` through `OnParamChange`,
`L6SharcToneMIDITranscoder.EncodeParamChange` and
`WrapVariaxMessage`. Current file metadata and saved-tone recall cover
only part of this behavior. Earlier #232 tests bound a specific procedure.

Acceptance

- Verify which linked controls apply to the Variax 300/600 by family and
  compare their messages in fake transcripts. Verify that choosing a
  linked model updates the playing tone and linked guitar path without
  a saved-channel write or an extra PC.
- Cover attachment changes and closed-switch refusal. Establish a separate
  test procedure for any new live path.

### Match PODxt edit-buffer Get, Send, Merge and Swap

[#393](https://github.com/guirossibrum/VariaxWorkbench/issues/393) tracks hardware verification. [Behavior comparison](../../reference/podxt-edit-buffer-parity.md).

Parity audit P06 and the connected swap portion of S04. Match
`L6Editor.SendEditBuffer`, `L6PatchManager.RequestEditBuffer` and
`L6Editor.MergeEditBuffer`, `CopyCurrentPatchToSwapPatch`,
`CopySwapPatchToCurrentPatch` and `SwapCurrentPatch`. Our whole send
is a backup-bound hardware test, our Get verifies channel and packs, and
Swap currently exchanges file data.

Acceptance

- Compare field selection, metadata, sync flags and prompt/order for Get,
  Merge and both directions of Swap; use a distinguishable working tone
  and saved slot.
- Compare the bare original `03 75`/ `03 74` exchanges to current extra
  probes and backup checks. Obtain owner disposition on which checks
  belong to the approved test and which belong to the 1.0 action.
- Distinguish edit buffer from saved memory in every test. Preserve the
  whole-tone and automatic replay switches in a closed build.

### Align PODxt Write, Sync and device revert with Line 6 Edit's transactions

Parity audit P07. Match `L6PatchManager.Synchronize_Write`,
`Synchronize_Read`, `L6SharcTonePatchManager.SendDevicePatch` and
`EndSendPatchBlock`. Current Locker Sync uses a prepared backup,
typed per-slot confirmation, a fixed acknowledgement deadline, addressed
verification, and in-memory revert. The original sends a selected
write block and reads addressed device entries for revert.

Acceptance

- Compare single, selected and all-modified tone/setup batch messages,
  cancellation, save-to-file, explicit revert and lock state.
- Preserve G5/G7, the required restore procedure and owner-controlled
  switches. Obtain a decision on user confirmations, per-slot block end,
  acknowledgement deadline and read-back before changing store behavior.
- Test mismatched, silent, negative and unrelated replies with a fake link.
  Distinguish the staged/playing tone from persistent memory.

### Restore PODxt setup and targeted patch transfer actions

Parity audit P08. Match `L6SharcToneEditor.GetSendCurrentPatch`,
`SaveAsAmpSetup` and `SaveAsFXSetup`. Setup browsing and the guarded
store primitive currently exist in the Locker, while the editor's
partial live apply, targeted send and setup-save workflows are incomplete.

Acceptance

- Compare available source/target kinds and fields copied. Verify Amp
  Setup's confirmed immediate store and FX Setup's staged synchronization,
  with separately approved memory writes.
- Test cancellation, incompatible shapes, name/dirty-state updates, and
  working-buffer versus stored-slot traffic independently.
- Reuse the P07 store decision and preserve existing path approvals.

### Restore PODxt Randomize and Mutate

Parity audit P09. Match `L6SharcToneEditor.OnAction` and
`L6Editor.RandomizeCurrentPatch` for the original control selections,
allowed values, mutation behavior and optional whole-buffer change.

Acceptance

- Compare seeded fixtures against the original supported-control and
  pack/model domains, retaining metadata and any controls the original
  leaves alone.
- Offline use emits no traffic. Connected use follows the owner-reviewed
  P06 full-buffer action and cannot store a slot.

### Match PODxt initial library refresh and edited-buffer import

Parity audit P10. Reconcile `L6PatchManager.RefreshBundle`,
`L6SharcTonePatchManager.RequestDeviceBank` and
`L6SharcToneEditor.OnPostRefresh`. Current automatic startup reads
128 tones and a verified playing tone. Full Locker Get reads all 299
entries. Original post-refresh queries globals 17/28 and conditionally
imports the working buffer.

Acceptance

- Compare startup, manual Refresh and Locker Get for bank/setup scope,
  probe order, missing edited-state response, and preservation of the
  original unsynchronized copy. Resolve extra clean-buffer traffic with
  the owner.
- Preserve #310 startup presentation and #306 bounded silence retry for
  the designated reads. Fake tests distinguish clean/edited launch,
  partial reads, unsupported packs and reconnect.

### Reconcile Variax editor audition and live-control timing with Workbench 1.75

Parity audit V02/V03 and V04 Send. Match
`L6VariaxPatchManager.SendDeviceEditBuffer` / `SendDeviceParamChange`,
`L6VariaxMIDITranscoder.EncodeParamChange` / `EncodeEBDifference` and
`L6VariaxEditor.OnParamChange`. Existing #204/#245 verification is an
approved design with dedicated build switches. This issue
covers remaining control mapping and cadence, not initial single-PC
switching (#388).

Acceptance

- Inventory each control's effect on the working buffer and confirm
  CC 79, no-op changes, differences, full uploads and tuning transition
  order against original offline traces.
- Compare the original immediate dispatch and the current coalescing,
  ACK wait and read-back. Obtain an explicit scope decision for any
  retained differences outside approved verification.
- Cover physical selection of a dirty destination, preserve the three
  Follow filters, and ensure zero sends with the switches closed.

### Reconcile Variax Get, Refresh and backup scope with Workbench 1.75

Parity audit V04 Get and V07. Reference `RequestDeviceEditBuffer`,
`RequestDevicePatch`, `RequestDeviceBank`, `BeginGetPatchBlock`,
`EndGetPatchBlock` and `OnPostDeviceTask` in `L6VariaxPatchManager`.
Original current Get reads two metadata blocks. Rust Get reads the full
program. The original librarian bulk tasks and current verified return
differ in DSP use and playback restoration.

Acceptance

- Compare exact metadata, PC, bank-name, DSP, timeout and return traffic for
  Get, Refresh, bank download and Save Backup Bundle, including a dirty
  playing buffer and cancellation. Keep G5 full-program backup as a
  distinct procedure.
- Match the original adoption and native bundle output where applicable.
  Resolve DSP and return behavior with the owner before any new send.
- Coordinate the V05 Read unmodified and post-task work with #205, and
  preserve approved #310 startup behavior.

### Restore Variax pickup presets and close the ordinary guitar status gaps

Parity audit V09/V10/V12 and status in V02. Match
`L6VariaxEditor.ShowPickupPresetDialog`, `AddPickupPreset`,
`LoadPickupPresets`, `SavePickupPresets`, `OnAction` and
`OnClipIndicator` / `OnDSPOverload` / `OnTuningOverride`. Workbench
supports pickup definitions/positions and named tunings. Its pickup
setup library and parts of the original status and definition workflow
still need parity.

Acceptance

- Compare preset fields, apply/save/delete behavior, local persistence
  and whether applying the preset changes the live buffer. Preserve #241's
  approved tuning-off presentation.
- Inventory original reachable definition reload and ordinary notice
  actions, including automatic pickup control selection and physical
  knob indication. Keep debug and unsupported-device paths outside this
  issue. Record missing capabilities explicitly and link #275 for any
  passive device coverage still pending.

### Match original editor file transitions and AskSave prompts

Parity audit S01, S02, S03, S04 and S08. Match `L6Editor.SetCurrentPatch` /
`AskSave`, `L6EditorApp.OnLoadFilePatch` and
`OnEditorSaveChangesToCurrentPatch`, and `L6Librarian.OpenFile`,
`SaveCurrentPatch`, `SaveSelectedPatches` and
`MaybeAskRenameFileToMatchPatch`. The shared #342 Quit flow and #241
Variax file workflow remain approved.

Acceptance

- Trace New/Open/Edit/Preview/Load/Save/Save As, dirty selection change,
  failed save, Cancel and current-patch clipboard actions in both editors.
  Compare name prompts, incompatible-file behavior, current metadata and
  when each action auditions the playing buffer.
- Use fixtures to compare default patch content and original file formats.
  Keep protected sources untouched and preserve the approved close
  decisions. Keep connected audition behind applicable owner switches.
- Coordinate the PODxt connected Swap and bulk library actions with their
  own issues.

### Match Tone Locker and Variax librarian file and transfer operations

Parity audit V11, S03, S05, S06 and S07. Match `L6Librarian.actionPerformed`,
`LoadSelectedFileIntoDevice`, `LoadSelectedBundleBrowserPatchIntoDevice`,
`SendBundle`, `SaveSelectedToBundleBrowser`,
`L6PatchTree.ProcessDrop` / `RenameSelected`, and
`L6BundleBrowser.Preview`, `Unlock` and `AskClose`. For Variax direct
transfers use `L6VariaxEditor.OnStructuredPopupMenuSelect`. Existing staging
and local collection tools cover part of the workflow.

Acceptance

- Exercise tone/model vs bank vs bundle, collections/folders,
  single/multi-selection, direct Variax position/bank Get/Send, copy/paste,
  drag/drop, rename/delete/reorder,
  unlock/convert, file home navigation and individual browser close.
- Compare original Save selected and HTML scope against
  `L6BundleHTMLExport.ExportHTML` using synthetic documents. Verify
  source preservation and native format round-trips.
- Keep staged actions local unless the equivalent original auditions or
  explicitly Syncs. Coordinate any store or bank-name traffic with
  P07/V05/V06 and preserve hardware approvals.

### Reconcile original editing preferences, help and editor-window commands

Parity audit S09. Match the applicable behavior behind
`L6EditorApp.ShowPreferences`, `ShowEditor`, `ShowLibrary`,
`ShowHelp`, `ShowHelpOnline`, `ShowAboutDialog` and
`ShowTipOfTheDayDialog`. The native connection UI is allowed to differ.

Acceptance

- Inventory reachable preferences and defaults in both original apps,
  including those that affect editing, library state or model lists.
  Compare persisted state and results on restart.
- Match the original editor and librarian visibility workflows and help
  outcomes where applicable. Obtain an owner disposition for any omitted
  Tips/Help feature. Use offline fixtures and avoid third-party contact.

### Decide release 1.0 equivalents for CustomTone and legacy update handoffs

Parity audit S10. Review reachable `L6EditorApp.IsCustomToneEnabled`,
`ShowToneTransfer`, `UploadCurrentTone`, `LoadPatchFromURL`,
`OnLoadCustomTonePatch`, `OnLoadCustomToneBundle` and
`RunL6Monkey` calls for both supported configurations. Local file open
covers downloaded compatible files. The integrated search/upload surfaces
and legacy external launcher have no current equivalent.

Acceptance

- Identify the original enabled contexts and user outcomes offline.
  Record the owner's decision for each outcome, including whether a
  local import or external handoff satisfies it.
- Preserve self-contained normal operation and the owner rule on firmware
  installation/reset. No third-party contact without direct authorization.

## Existing issues

### #386 and #388 — close selection parity with the corrected Swing ordering

Audit P01/V01. In both originals `L6Editor.SetCurrentPatch` sends
synchronously before Swing can paint the selected preset. Keep the approved
one-shot/failure/FIFO cases and mark this ordering as a match. #386 is
integrated in `724595fa`, pending hardware verification. Keep #388's original
knob filters and build switch. Track remaining clean physical-PC and
dirty replay gaps with the PODxt Follow and Variax audition drafts.
[Corrected #386 trace](https://github.com/guirossibrum/VariaxWorkbench/issues/386#issuecomment-7257244277)

### #205 — finish original Variax Sync branches and independent bank-name rows

Audit V05/V06. Check `L6PatchManager.Synchronize` and
`L6VariaxPatchManager.RequestBankName` / `SendBankName`, original bank
ordering, `RequestDevicePatch` metadata-only revert, DSP block and
`OnPostDeviceTask`. Include selected/all/revert/save-to-file/close cases.
Add separate bank-name pending state and prove it cannot be silently
included in a model write. Preserve the approved preset verification and
silence stop. Verify the bank-name backup and independent restore procedure.
Record hardware storage and recovery evidence separately.

### #206 — match the String Volume Setup dialog and Piezo branch

Audit V08. Use `L6VariaxStringVolumeDialog.Show`, `SendVolumes`,
`OnAction`, and `L6VariaxDevice.SetDSPEnabled` and
`WriteStringVolumes` as references. Compare six-word audition update,
Piezo on/off and cleanup, original Cancel and OK behavior, and current
RAM verification. Obtain the owner's disposition on the extra checks
and a separately approved recovery and persistence check for the
global store. Keep the existing switches and prove closed-switch and
cancel behavior offline.
