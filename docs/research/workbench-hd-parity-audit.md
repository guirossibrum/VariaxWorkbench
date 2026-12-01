# Workbench HD parity audit

Parity of Workbench HD 2.15 against this app, for
[#476](https://github.com/guirossibrum/VariaxWorkbench/issues/476). The
action ids are the [inventory](../reference/workbench-hd-inventory.md). The planned
modules are the [tab design](../design/workbench-hd-design.md).

**Match** means source or offline evidence supports the scoped behavior.
**Approved deviation** cites an owner decision in the register below.
**Open** means the behavior is not in the app yet, or a trace is still
missing. USB, drivers, and OS integration may differ under #389. That
allowance is not a row in the register.

The 27 action rows contain **0 Match**, **0 Approved deviation**, and
**27 Open**. No Workbench HD family is registered, so no row can be Match
yet. A later issue may move a row when its offline acceptance passes.

## Approved deviations from Workbench HD 2.15

None.

## Action rows

| ID | Original, from the inventory | Finding |
| --- | --- | --- |
| H01 | Detect scans USB MIDI, then OS MIDI, then sends `0x2A` and `0x18` for product `0x70005`. | **Open**. Draft issue 12. |
| H02 | `SetCurrentGuitar` sets the `POD HD` and `Helix` flags from the port name. | **Open**. Draft issue 11. |
| H03 | Ping redetects after 250 ms and sends no SysEx. | **Open**. The caller of event `0x2C` is unverified. |
| H04 | Sleep takes the event parameter. | **Open**. The body was not opened. |
| H05 | Program `(bank * 5 + slot) & 0x7F`, status `0xC0`, or `0xCF` when the Helix flag is set, then 500 ms. | **Open**. Draft issue 12. |
| H06 | Incoming controller `0x4F` updates BODY parameter 5 unless a transfer is ignoring the knob. | **Open**. The outgoing tone message is unverified. |
| H07 | On-screen body, pickup, wiring, and tone edits go through `SendParam` and the group generators. | **Open**. Draft issue 6 covers the document. Per-control wire bytes stay open. |
| H08 | Send edit buffer is one `0x43`. | **Open**. Draft issue 14. The partial `0x43` apply is unfinished in #506. |
| H09 | Request edit buffer is one `0x44` with program `0x7F` below `0x0200006A`, otherwise four `0x21` chunks. | **Open**. Draft issue 13. |
| H10 | Download selected presets, command 300, reads through the HD transfer helper. | **Open**. Draft issues 9 and 13. |
| H11 | Download all, command 302, reads 12 banks of 5. | **Open**. Draft issues 9 and 13. |
| H12 | Upload selected presets, command 301, commits with `0x43` and `0x61`. | **Open**. Draft issue 14. Ships labelled untested after that offline transcript. |
| H13 | Upload all, command 303, writes a backup file, then 12 by 5. | **Open**. Draft issues 10 and 14. |
| H14 | Progress dialog for the transfer, with load and save error fourccs. | **Open**. Cancel's effect on the state machine is unverified. |
| H15 | Global String Levels reads `0x57`, updates `0x54`, and stores `0x56`. | **Open**. Draft issue 15. The 44-byte layout versus 1.75 is unverified. |
| H16 | Alternate tunings send `0x3D` and request `0x1B`. Knob names follow the model byte. | **Open**. Draft issues 7 and 15. Which button calls which builder is unverified. |
| H17 | Pitch FX rename, delete, and the pitch, cents, and mix columns. | **Open**. Opcode bytes are unverified. |
| H18 | Six displayed string offsets, range −12..+12, stored as `LIST/TUNE`. | **Open**. Draft issue 3. The musical unit is unverified. |
| H19 | Open, Save As, bank, bundle, recent files, and the preset folder. File IO sends nothing. | **Open**. Draft issues 1, 2, and 8. |
| H20 | Copy preset, paste preset, revert, undo, redo, and select all. | **Open**. Draft issues 6 and 9. Whether paste sends `0x43` is unverified, so the draft does not send. |
| H21 | Local Help opens the bundled PDF. About shows the version and the 2013 credit. | **Open**. The online URL was not recovered. |
| H22 | `OnPrefs` returns immediately. Stored keys are `DontAsk`, `AltTuning`, `WindowPos`, `MRU`, and `LastDir`. | **Open**. The empty function is the original. The app has no HD tab yet. |
| H23 | Device Info shows the MIDI name, the model-byte label, the version, and Rescan. | **Open**. Draft issue 7. What image id 52 depicts is unverified. |
| H24 | Invalid body or pickup, and a failed string-level read, use `EMDB`, `EMDP`, and `ESLG`. | **Open**. The producers were not opened. |
| H25 | Extract all models is app command 3. | **Open**. No English menu title was recovered. Deferred in the design. |
| H26 | Startup names `FactoryPresets.bun`, `LastGuitarPresets.bun`, and `AltTunings.dat`. | **Open**. Draft issue 10. Read versus write around each string is unverified. |
| H27 | A dated `.bun` backup name, labelled with the model or with `User`. | **Open**. Draft issue 10. The name itself sends no SysEx. |
