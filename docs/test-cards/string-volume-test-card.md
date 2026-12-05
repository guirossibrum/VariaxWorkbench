# String Volume Setup · #206 owner test card

See the [generated switch state](../switch-state.md) for current String
Volume availability. Use the verified Variax 600 firmware 3.10 through the
verified PODxt Live firmware 3.01 when the owner approves a test. These six
calibration-like levels affect every model. A preset-library backup excludes
them.

## Read, preview and Cancel

1. Preserve the private six-word RAM backup with the approved owner test
   command below before trying the editor. Note the playing model and its
   sound.
2. Open **String Volume Setup**. Check the six sliders in E, A, D, G, B, E
   order and the global-level warning. The first read is one `0x57`.
   As each nonzero slider initializes, it sends the six positions so far
   with `0x54`, in low-to-high order.
3. Lower one string a small amount and listen to that string and a
   neighboring string. Each slider change sends six words with `0x54`.
4. Press **Cancel** and check that the starting string balance returns.
   The editor sends one `0x54` from the starting fractions it kept in memory,
   using the legacy polarity conversion. It then releases the bridge. The
   owner evidence procedure below saves and verifies the exact RAM words.
5. Keep the private capture and original evidence. Stop if the starting
   balance fails to return or the connection is interrupted.

## Owner evidence procedure

The CLI `device string-volume test preview BACKUP_DIR LOW_E A D G B HIGH_E`
requires the separately approved read and edit paths, `--yes`, and
`--confirm`. It creates a fresh backup folder, verifies
`MANIFEST.sha256`, and checks temporary set and restore with `0x57`.
Its 18-byte `string-levels-ram.bin` retains the six original words in
high-to-low wire order, with three big-endian bytes per word. Keep those
bytes before proceeding to the editor test. Press Enter to restore the
starting words and release the link.

The separately approved `test store` variant saves
`*.before-store-ram.bin`, compares a fresh RAM read to the saved value,
and sends one `0x56`. If evidence cannot be saved or matched, stop.
After an uncertain store delivery, preserve the evidence and stop.

## Later test · OK and persistence

1. Obtain separate G7 approval and an agreed procedure for recovering the
   saved global levels before the first store test.
2. Open the editor dialog, change a level, and press **OK**. Verify one
   `0x56` after the last slider update and before checked release. A
   successful send establishes delivery only.
3. Verify persistence using the separately approved procedure that reloads
   the six levels from flash. Compare against the expected saved words.
   A same-session `0x57` reply establishes RAM state only.

Native Cancel, OK and release evidence remains open in
[#206](https://github.com/guirossibrum/VariaxWorkbench/issues/206). Track
persistence in the same owner verification under
[#461](https://github.com/guirossibrum/VariaxWorkbench/issues/461).

[#181's firmware trace](../reference/variax-string-levels.md) places
`0x56` erase and programming in the PE4-clear window at numeric index 4,
with no spare. Its relationship to the bit-set preset window remains
unresolved.

## Post-1.0 · Piezo

Both shipped Workbench 1.75 dialogs omit the Piezo checkbox from their
layout. `L6VariaxStringVolumeDialog.OnAction` calls
`L6VariaxDevice.SetDSPEnabled`; `L6VariaxDevice.OnClose` enables DSP at
device close. Piezo listening is outside this test. Testing it would require
separate owner approval and a recovery procedure for an interrupted link
while bypassed.
