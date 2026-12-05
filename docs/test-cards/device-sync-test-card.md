# First Write to device and Sync (#205)

Write to device, Sync and bank-name store are enabled. Run each with its
own confirmation. This test card keeps a backup for its restoration checks. Use the Variax 600 on 3.10 and PODxt Live on
3.01. Leave Follow and Live editing off. Import a complete, verified
byte-level library backup and prepare the candidate Workbench reference
images using the [reference recipe](live-edit-test-card.md). The source
backup stays intact. Test deliberately audible variants and keep the exact
source `.vwm` files. Agree on the restore commands for each target before
starting. For Spank 1 and Spank 2 these are flash positions 14 and 13 in
the [approved restore procedure](variax-any-selection-test-card.md).

## Write to device

1. Select **Spank 1** on the guitar and confirm the normal sound. In the
   editor, prepare the tuning-enabled variant on Spank 1. Right-click **Copy**
   on Spank 1 and **Paste** on **Spank 2**. Both positions should be marked
   modified. Select Spank 1 and choose **Model actions → Revert to unmodified
   model…**, or right-click Spank 1 and choose **Read unmodified from device**.
   Confirm the named slot before starting the read.
   Confirm that the original Spank 1 plays and that its marker clears.
2. Right-click **Spank 2** and choose **Write to device**. Check that the
   confirmation names Spank 2 and the intended model, then select
   **Overwrite**. Wait for the acknowledgement and check that only the
   Spank 2 marker clears. Select Spank 2 on the guitar and check that the
   tuning-enabled model plays.
3. The editor uploads once with `0x43`, waits 100 ms, sends one `0x61`
   for flash position 13, and waits up to 15 seconds for `0x71`.
   Restore and verify the original Spank 2 with the approved procedure
   before moving on to Sync.

## Sync

1. With the original Spank 1 and Spank 2 restored and backed up, prepare
   one distinct approved edit in each position. Use a clear tuning change
   in one and a clearly different pickup or body in the other. Start on
   **Spank 1** and confirm that the guitar still plays its unmodified sound.
2. Choose **Sync**. Confirm the dialog lists two modified models, both selected. Choose
   **Write selected to Variax**, then review and confirm **Overwrite**
   for Spank 1 and Spank 2 only. The editor sends one store and waits for
   one acknowledgement per slot. After completion, select and play both
   slots on the guitar and compare their sounds with the planned edits.
3. Check that **Sync** now shows “There are no modified tones!” Restore
   both originals with the approved procedure. A separate Sync test may
   choose **Read unmodified selected from Variax** and confirm it replaces the
   editor copies with stored models without issuing a store.

Leave the knobs and selector alone during reads and stores. The editor
stops the batch on the first missing or unexpected acknowledgement.
Report which slots were acknowledged and which you confirmed by playing.
Follow the result’s spare-group instructions before attempting another
write or restore. The owner test tools have a separate full read-back
procedure.

## Offline close and quit checkpoint

The headless checks use a simulated verified attachment and a synthetic
library. They exercise both closing the Variax tab and quitting the app.

- With pending positions in a library downloaded on the current
  attachment, the warning counts those positions. The count includes a
  pasted position whose model bytes match its previous contents.
  **Keep editing** cancels and preserves the document, pending markers
  and attachment. **Save a copy…** saves the library bytes to a new file
  and keeps the warning open. **Discard changes** allows closing with
  positions still pending.
- An edited historical library uses the file prompt. **Keep editing**
  preserves its edits. A clean library or standalone preset closes directly.
- Close and quit never start a guitar store. **Write to device** and
  **Sync** have separate confirmations in the procedures above.


## Bank-name rows

On the verified attachment, rename one bank and edit one model. Sync lists
a checked name row and a checked model row. When the route and active
switches admit both rows, **Write selected to Variax** opens an overwrite
confirmation listing both targets. Uncheck the name to check that the
confirmation lists only the model. See the
[generated switch state](../switch-state.md) for current availability.

After separate approval to run this read test, select the bank-name row
alone and choose **Read unmodified selected from Variax**. Check that the
saved name replaces the edited name and the unrelated model edit remains.
The successful read establishes a new history baseline and clears Undo and
Redo. The read selects the bank's first position, waits
200 ms and requests its name with `0x6D`. With #399 post-task playback
enabled for an approved test, check the return to the editor's model.

For a name-only edit, check that tab close and Quit list the bank name.
Keep editing preserves the draft. A confirmed file copy preserves the name
in the copied library and satisfies the close warning. The active document
still has a pending bank-name row while attached.

Workbench 1.75 marks a bank synchronized when its name send returns. This
app reports the name as **Sent** and keeps its Sync row pending under the
[#342 verified-persistence rule](https://github.com/guirossibrum/VariaxWorkbench/issues/342#issuecomment-7247798909).
Any owner bank-name store test still requires direct approval and the
[device acceptance requirements](bank-name-sync-design.md#device-acceptance-boundary).
Native Sync and Revert acceptance remains open in
[#205](https://github.com/guirossibrum/VariaxWorkbench/issues/205).
Bank-name persistence and recovery remain tracked in
[#461](https://github.com/guirossibrum/VariaxWorkbench/issues/461).
