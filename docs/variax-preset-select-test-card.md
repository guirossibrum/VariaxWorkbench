# Variax preset selection owner test

[#388](https://github.com/guirossibrum/VariaxWorkbench/issues/388) uses the
saved-preset branch of Variax Workbench 1.75. The reference path is
`L6VariaxEditor` → `L6Editor.SetCurrentPatch` →
`L6PatchManager.SendEditBufferOrPC` → `ChangeDeviceProgram`.
The owner chose to update the screen after the send.

Use a reviewed owner-test build with only `VARIAX_PRESET_SELECT_LOCKED`
opened by direct owner approval. Use the verified Variax 600 and PODxt Live,
and complete ordinary Device Check and guitar-library loading before
starting. Choose two or three synchronized stored presets with distinct
sounds. Keep any guitar working-buffer edits you need before switching
presets.

1. Select a different preset. Check that the sound changes before the
   selected model and its controls change on screen. Click that same preset
   again. For each selection, check the session log for one
   `VariaxPresetSwitch` send, its result and the applied selection under the
   same operation. There should be zero reads, read-back exchanges or
   resends under that operation.
2. Click three known presets quickly. Compare the order of the Program
   Changes and applied selections with the click order. Confirm the last
   preset is the one heard and displayed.
3. Turn the guitar preset knob with Follow on. Confirm the editor follows
   after its usual settling period and that this action sends no Program
   Change. Check the editor's unsynchronized preset locally with the
   working-buffer Live switch closed.
4. Close the editor to release the rig. From the matching owner-test CLI
   build, run `device select variax "T-Model" 1 --unit ID --yes --confirm --json`
   with the Variax unit ID. Confirm the CLI verifies the PODxt Live and Variax
   identities before its one Program Change. Check USB release, the `sent`
   result and zero preset reads or resends. Record the OS, build and
   session-log operation IDs.

The fake-transport tests cover a failed send and verify that the editor keeps
the previous preset. If a failure occurs on the rig, stop and retain its
session log for review. Physical acceptance requires the owner's run.
