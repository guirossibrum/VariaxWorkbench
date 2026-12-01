# Original editor file transitions

[#401](https://github.com/guirossibrum/VariaxWorkbench/issues/401) covers
[S01–S04 and S08](reference/original-parity-history.md#shared-file-librarian-and-lifecycle-actions).
The source trace applies to Line 6 Edit 3.06 on PODxt Live and Variax
Workbench 1.75 on Variax 300/600. Device behavior below is from static
inspection. The fixture checks use headless original file codecs and a
recording transmitter.

| Audit | Original action and order | Workbench coverage or gap |
| --- | --- | --- |
| S01 | `L6Librarian.OpenFile` checks the current path, then reads the file type. `L6EditorApp.OnLibrarianApproveFileToOpen` treats reopening the current file as a request to show the editor. A bundle opens its browser. An individual patch goes through compatibility and then `OnLoadFilePatch`. A translated file loses its source path, so a later Save asks for a destination. Unsupported format and incompatible target follow separate error paths. | Both editors validate a selected candidate before AskSave and skip an already-open named model or tone. PODxt, PODxt Pro, and GuitarPort tone data follow the data-compatible import path to PODxt Live. An imported tone retains its original file on disk and opens as an untitled draft. The #241 Variax flow opens in the same tab and parks its library separately. |
| S01, P06, V04 | `L6BundleBrowser.Edit` and `Preview` choose the same one patch and differ in whether the editor is brought forward. `L6Librarian.OpenPatch` hands a browser patch to `OnLoadFilePatch` and a device patch to `OnLoadDevicePatch`. Successful file/bundle selection installs the patch, sends its connected working buffer, then updates controls. Device selection follows the synchronized/unsynchronized decision in P01/V01. | PODxt Locker Preview is a passive preview, and Edit opens a local stage. Variax `adopt_opened_document` changes the local file state. Audition admission and Preview/Edit behavior still need editor integration. The #241 placement operation stays separate. |
| S03, P06, V04 | `L6EditorApp.NewPatch` clones `L6Device.GetDefaultPatch` and goes through `SetCurrentPatch` as a clean, untitled patch. Successful connected selection auditions it. `L6Device.CreateDefaultBundle` supplies the fixed topology. | The Workbench Variax file constructor agrees with the original model name, target, version and all six model records, including parameter type and bits. The current Variax New requests a destination up front. PODxt New constructs a local file tone. In an isolated PODxt Live encoder comparison, 126 of 128 controller bytes agree. CC 40 is 64 in Java and 0 in Rust. CC 101 is 0 in Java and 127 in Rust, which explicitly creates the starter with No Variax. |
| S02 | `L6Librarian.SaveCurrentPatch` suggests the patch name for an untitled Save or Save As. With a source file, `MaybeAskRenameFileToMatchPatch` compares the current patch name and basename. When enabled, a mismatch offers Rename, Keep name and Cancel. The rename selects a destination based on the patch name. After successful explicit Save/Save As, `L6Editor.AbandonBundle` detaches a device/browser patch with the edit-buffer send suppressed. | #241 keeps Variax same-file atomic Save and non-overwriting Save As. Both file editors offer Rename, Keep name, and Cancel for a mismatched source basename. Rename publishes a new file and adopts that path. Keep name saves atomically to the eligible source. Save As suggests the current patch name and uses non-overwriting publication. The existing library copy actions stay in the librarian. |
| S02, S08 | `L6Editor.AskSave` prompts only when the dirty patch has a source file or is untitled. The ordinary device and browser modes track their own Sync or library changes. Yes calls `OnEditorSaveChangesToCurrentPatch`, No allows the change, and Cancel rejects it. Cancelling the destination for an untitled Yes rejects the change. The original named-file callback reports an I/O failure but still returns success. Explicit Save and untitled AskSave return failure when the writer fails. | Under the #401 owner decision, both editors abort after a failed Yes, retain the dirty draft, and report that the changes were not saved. The shared policy point is `continue_after_failed_named_ask_save`. Quit checks unsynchronized device items separately. Dirty file libraries use a bundle-close prompt. The #342 shell defers discard until the shared close is approved. |
| S08, P01, V01 | `L6Editor.SetCurrentPatch` calls the family preselection hook before AskSave. If AskSave rejects the transition, it retains the current patch and file. On the paths for which the original did not request a device selection send, it calls `SendEditBuffer` on the old patch. An explicit selection that has yet to send does not replay it. `L6EditorApp.OnEditorClosed` calls AskSave without a replay. | Variax and PODxt file replacement Cancel currently preserve the local draft. Applying the original distinction to working-buffer replay belongs in the editor paths with first-run owner switches. #388 owns the Variax explicit preset selection send. |
| S04 | `L6Editor.CopyCurrentPatchToClipboard` is local. Paste and swap-buffer application use `L6PatchManager.SetCurrentPatchData` and `L6Patch.CopyModelDataFrom`: the destination keeps its identity and file metadata, the model data is cloned, and a device position is marked unsynchronized. A connected application sends the working buffer with no AskSave or stored write. The swap buffer is separate from the clipboard. The first Swap only seeds the buffer. | Both file stages have current-patch Copy/Paste and individual Swap Buffer directions. They preserve destination metadata. The Variax #205 slot Paste remains a separate librarian operation. #393 owns connected PODxt Swap. #402 owns bulk export and library transfers, including the remainder of `SaveSelectedPatches`. |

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
false in both builds. The additional translation fallback for Bass PODxt
destinations in `L6ToneCompatibilityFilter.CanTranslate` is disabled as well.
Ordinary compatibility and translation still have their own enabled routes.
The library browser `L6BundleBrowser.AskClose` belongs to #402. The
`closeedit` handler in `L6EditorApp.OnAction` hides the editor without calling
AskSave. The shipped Windows and macOS menus have no binding to that handler.

## Save-failure audit

The independent second opinion confirmed the same behaviour in the Windows
and macOS versions of both original editors. A failed write after Yes for a
file-backed patch displays an I/O error and returns success to the caller.
`L6Editor.SetCurrentPatch` then clears the dirty state and replaces the patch.
A device Program Change can reach this path through
`L6Editor.OnMIDIPatchChange`. Quit exits. `L6EditorApp.OnEditorClosed` clears
the filename and dirty mark and hides the editor, so the edits can remain in
memory until the next switch or Quit drops them without warning.

An untitled patch save failure aborts the action. A failed
`L6BundleBrowser.AskClose` Save keeps the browser open. The original writer
can still leave the target missing, empty or partial. The separate
`L6EditorApp.OnAction` hide command skips AskSave, and Quit warns separately
about modified device tones. The owner approved retaining dirty edits and
aborting a failed transition with an explicit error, and reaffirmed
temporary-file publication for saves.
[Approved deviations](original-parity-audit.md#approved-deviations-from-the-originals)
· [#401 owner decision](https://github.com/guirossibrum/VariaxWorkbench/issues/401#issuecomment-7258183166)

## Offline reference checks

`tests/editor_file_original.rs` contains opt-in tests. The Workbench check
takes the extracted default model in `VARIAX_ORIGINAL_DEFAULT_MODEL` and the
output from `InspectPreset` in `VARIAX_DEFAULT_JAVA_SUMMARY`. To verify that
Java can open the Rust-generated default, supply a fresh
`VARIAX_GENERATED_DEFAULT_MODEL` output and run `InspectPreset` on it as well.
The PODxt check takes the output of `VerifyPodxtLocker defaults` in
`PODXT_DEFAULT_JAVA_CONTROLLERS`. Both inputs come from local, ignored
extractions. The PODxt test asserts the currently observed differences so
its reference can be rerun during the follow-up. The import test takes the
original PODxt default in `PODXT_ORIGINAL_DEFAULT_TONE` and checks the target
and preservation of the vendor source. The existing Tone Locker
reference covers native generated bundles in both directions.
