# Original editor file transitions

[#401](https://github.com/guirossibrum/VariaxWorkbench/issues/401) covers
[S01–S04 and S08](original-parity-audit.md#shared-file-librarian-and-lifecycle-actions).
The source trace applies to Line 6 Edit 3.06 on PODxt Live and Variax
Workbench 1.75 on Variax 300/600. Device behavior below is from static
inspection. The fixture checks use headless original file codecs and a
recording transmitter.

| Audit | Original action and order | Workbench coverage or gap |
| --- | --- | --- |
| S01 | `L6Librarian.OpenFile` checks the current path, then reads the file type. `L6EditorApp.OnLibrarianApproveFileToOpen` treats reopening the current file as a request to show the editor. A bundle opens its browser. An individual patch goes through compatibility and then `OnLoadFilePatch`. A translated file loses its source path, so a later Save asks for a destination. Unsupported format and incompatible target follow separate error paths. | PODxt `request_stage_document_logged` parses before prompting. It currently rejects compatible PODxt files tagged with the desktop PODxt target. Variax's #241 Open prompts before the picker and keeps single models separate from the parked library. The Variax document reader checks the FORM and target family before accepting the model or library. |
| S01, P06, V04 | `L6BundleBrowser.Edit` and `Preview` choose the same one patch and differ in whether the editor is brought forward. `L6Librarian.OpenPatch` hands a browser patch to `OnLoadFilePatch` and a device patch to `OnLoadDevicePatch`. Successful file/bundle selection installs the patch, sends its connected working buffer, then updates controls. Device selection follows the synchronized/unsynchronized decision in P01/V01. | PODxt Locker Preview is a passive preview, and Edit opens a local stage. Variax `adopt_opened_document` changes the local file state. Audition admission and Preview/Edit behavior still need editor integration. The #241 placement operation stays separate. |
| S03, P06, V04 | `L6EditorApp.NewPatch` clones `L6Device.GetDefaultPatch` and goes through `SetCurrentPatch` as a clean, untitled patch. Successful connected selection auditions it. `L6Device.CreateDefaultBundle` supplies the fixed topology. | The Workbench Variax file constructor agrees with the original model name, target, version and all six model records, including parameter type and bits. The current Variax New requests a destination up front. PODxt New constructs a local file tone. In an isolated PODxt Live encoder comparison, 126 of 128 controller bytes agree. CC 40 is 64 in Java and 0 in Rust. CC 101 is 0 in Java and 127 in Rust, which explicitly creates the starter with No Variax. |
| S02 | `L6Librarian.SaveCurrentPatch` suggests the patch name for an untitled Save or Save As. With a source file, `MaybeAskRenameFileToMatchPatch` compares the current patch name and basename. When enabled, a mismatch offers Rename, Keep name and Cancel. The rename selects a destination based on the patch name. After successful explicit Save/Save As, `L6Editor.AbandonBundle` detaches a device/browser patch with the edit-buffer send suppressed. | #241 keeps Variax same-file atomic Save and non-overwriting Save As. Current Variax Save As suggests a name with an edited suffix. PODxt uses Save Copy. The original mismatch choice still needs editor and CLI wiring, using non-overwriting publication for a new filename. |
| S02, S08 | `L6Editor.AskSave` prompts only when the dirty patch has a source file or is untitled. The ordinary device and browser modes track their own Sync or library changes. Yes calls `OnEditorSaveChangesToCurrentPatch`, No allows the change, and Cancel rejects it. Cancelling the destination for an untitled Yes rejects the change. The original named-file callback reports an I/O failure but still returns success. Explicit Save and untitled AskSave return failure when the writer fails. | Variax Save keeps its source and dirty edits on failure. The pending file action stays available. PODxt holds the candidate and only adopts it after a successful copy or Discard. Before matching the named-file exception's continuation, obtain an owner decision because adopting the candidate can abandon unsaved edits after a failed write. #342 controls shared Quit. |
| S08, P01, V01 | `L6Editor.SetCurrentPatch` calls the family preselection hook before AskSave. If AskSave rejects the transition, it retains the current patch and file. On the paths for which the original did not request a device selection send, it calls `SendEditBuffer` on the old patch. An explicit selection that has yet to send does not replay it. `L6EditorApp.OnEditorClosed` calls AskSave without a replay. | Variax and PODxt file replacement Cancel currently preserve the local draft. Applying the original distinction to working-buffer replay belongs in the editor paths with first-run owner switches. #388 owns the Variax explicit preset selection send. |
| S04 | `L6Editor.CopyCurrentPatchToClipboard` is local. Paste and swap-buffer application use `L6PatchManager.SetCurrentPatchData` and `L6Patch.CopyModelDataFrom`: the destination keeps its identity and file metadata, the model data is cloned, and a device position is marked unsynchronized. A connected application sends the working buffer with no AskSave or stored write. The swap buffer is separate from the clipboard. The first Swap only seeds the buffer. | The Variax #205 library Copy/Paste workflow is separate from current-patch model-only Paste. PODxt has local swap settings. #393 owns connected PODxt Swap and #402 owns bulk export and library transfers, including the remainder of `SaveSelectedPatches`. |

## Shipped controls

Both builds install `L6EditorApp.AppMenuBar` with its editor branch enabled.
That branch contains Save, Save As, Copy All Settings, Paste All Settings,
and the three Swap Buffer actions. The same menu installs New and Open for
both editor and librarian. `L6BundleBrowser` exposes Edit and Load for a
compatible single selection through its button and popup enable checks.
`L6Librarian.MaybeAskRenameFileToMatchPatch` defaults to asking.

The device-store prompt inside `L6Editor._OnSetCurrentPatch` is unreachable
in both shipped builds. The private discard-on-patch-change switch initializes
to false and has no setter or assignment that enables it. The force-mark
translated option used by `L6TonePatcher.TranslatePatch` also defaults to
false in both builds. Ordinary compatibility and translation still have
their own enabled routes. The library browser `L6BundleBrowser.AskClose`
belongs to #402.

## Offline reference checks

`tests/editor_file_original.rs` contains two opt-in tests. The Workbench check
takes the extracted default model in `VARIAX_ORIGINAL_DEFAULT_MODEL` and the
output from `InspectPreset` in `VARIAX_DEFAULT_JAVA_SUMMARY`. To verify that
Java can open the Rust-generated default, supply a fresh
`VARIAX_GENERATED_DEFAULT_MODEL` output and run `InspectPreset` on it as well.
The PODxt check takes the output of `VerifyPodxtLocker defaults` in
`PODXT_DEFAULT_JAVA_CONTROLLERS`. Both inputs come from local, ignored
extractions. The PODxt test asserts the currently observed differences so
its reference can be rerun during the follow-up. The existing Tone Locker
reference covers native generated bundles in both directions.
