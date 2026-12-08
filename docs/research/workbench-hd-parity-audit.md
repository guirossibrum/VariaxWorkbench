# Workbench HD parity audit

Parity of Workbench HD 2.15 against this app, for
[#476](https://github.com/guirossibrum/VariaxWorkbench/issues/476). The
action ids are the [inventory](../reference/workbench-hd-inventory.md). The layout is
the [tab design](../design/workbench-hd-design.md).

**Match** means source or offline evidence supports the scoped behavior.
**Approved deviation** cites an owner decision in the register below.
**Open** means the behavior is not in the app yet, or a trace is still
missing. A pick below is a recommendation. It is not an approved deviation
until the owner says so. USB, drivers, and OS integration may differ under
#389. That allowance is not a row in the register.

The 27 rows contain **0 Match**, **0 Approved deviation**, and **27 Open**
for complete parity. The register records approved behavior within those rows.
Twelve rows apply an existing Workbench 1.75 decision. The other
fifteen recommend an option. Several of those cite a 1.75 decision that
does not cover the HD action. The full
HD behavior, the 1.75 counterpart, the evidence label, the options, and the
module names are in
[research/workbench-hd-parity.json](../../research/workbench-hd-parity.json).

## Approved deviations from Workbench HD 2.15

| Row | Owner decision |
| --- | --- |
| H02 | Extend Workbench HD to supported VDI hosts once their capabilities are established. [#530 owner decision](https://github.com/guirossibrum/VariaxWorkbench/issues/530#issuecomment-7332521476) |
| H26 | Ask before writing `LastGuitarPresets.bun` and `AltTunings.dat` on exit. [#476 answer 8](https://github.com/guirossibrum/VariaxWorkbench/issues/476) |

Owner answer 9 leaves `DontAsk` unused. Answer 2 applies the atomic creation
rule to H27.

## Rows

| ID | What Workbench HD 2.15 does | Recorded 1.75 decision | Pick | Verdict |
| --- | --- | --- | --- | --- |
| H01 | USB MIDI, then OS MIDI, then `0x2A` and `0x18`, only for product `0x70005`. | #389: native transport may differ; message order stays. | Verify the product before setup and the model query. | Offline exchange verified in [#531](https://github.com/guirossibrum/VariaxWorkbench/issues/531). Native scan and firmware admission remain open. |
| H02 | `POD HD` and `Helix` come from the port name and change chunking and status bytes. | None. `variax_follow` is the 300/600 flag. | Shared `WorkbenchHdCaps` and fake transport checks for the three original host policies. | Open for live parity. Offline [#530](https://github.com/guirossibrum/VariaxWorkbench/issues/530). |
| H03 | Event `0x2C` redetects after 250 ms and sends no SysEx. The caller is unverified. | None. | Leave it out until the caller is named. | Open |
| H04 | Event `0x2E` calls `SleepMode`. The body was not opened. | None. | Leave it out until the body is opened. | Open |
| H05 | Program `(bank * 5 + slot) & 0x7F`, status `0xC0` or Helix `0xCF`, then 500 ms. | #386 paints after the send. #389 covers the transport. | Publish the selected slot after a successful send and settle. | Offline exchange, editor row and CLI `--slot` verified with fake links in [#531](https://github.com/guirossibrum/VariaxWorkbench/issues/531). Live admission remains open. |
| H06 | Incoming `0x4F` writes BODY index 5 unless a transfer ignores the knob. | V02 follow is CC 79. No decision names `0x4F`. | Incoming only. Do not send CC 79 and do not invent an outgoing tone. | Open |
| H07 | On-screen edits go through `SendParam` and the group generators. Per-control opcodes are unverified. | #448 is local history. #426 drops the backup on a live send. #405 says use HD's own messages. | Edit locally. Send nothing until each generator is traced. | Open |
| H08 | Send edit buffer is one `0x43`. No 100 ms and no `0x61` in that function. | #405: no extra read-back. #426: no library backup on a live send. The 1.75 100 ms plus `0x61` sequence is the store, H12. | Apply #405 and #426. One `0x43`. Do not claim the unfinished #506 partial apply. | Open |
| H09 | One `0x44` with program `0x7F` below `0x0200006A`, otherwise four `0x21` chunks. | #405. 1.75 reads two `0x3C` blocks. | Apply #405. Do not send the 1.75 read. | Open |
| H10 | Download selected, command 300, reads through the HD transfer helper. | #405. 1.75 Read and Sync are a different procedure. | Apply #405. Do not call Variax Sync. The helper body is still unopened. | Open |
| H11 | Download all, command 302, reads 12 banks of 5. A successful detect can start it. | #405. | Apply #405. Same limit on the unopened helper. | Open |
| H12 | Upload selected commits with `0x43` and `0x61`, then a 5000 ms checksum wait. | #405. The 1.75 store also uses `0x61`, with a 100 ms gap and one `0x71` wait. | Apply #405. Do not insert the 100 ms or a full read-back. Ships labelled untested. | Open |
| H13 | Upload All attempts the dated User backup before the 12 by 5 store. An ordinary backup failure still leads to commit. | #405 for the procedure. #241 for the new file. | Apply both. The file uses the H27 name and an atomic create. | The shared workflow is verified with fake commit and release. Wire store and native connection remain pending. |
| H14 | Progress dialog, “2 of 60”, Cancel. Cancel's effect on the state machine is unverified. | #434 stops a 1.75 worker. Its DSP steps are not this dialog. | Show the dialog and stop the host worker. Leave the guitar state unverified. | Open |
| H15 | String Levels reads `0x57`, updates `0x54` (44 bytes), stores `0x56`. | V08 uses the same opcodes and a different encoding. #405 says use HD's exchange. | Reuse the dialog shell. Do not send the 1.75 payload. | Open |
| H16 | Alternate-tuning dialog. Send `0x3D`, request `0x1B`. Which button calls which builder is unverified. | #459 gates 1.75 tuning sends. It does not describe `0x3D`. | Use the two-list dialog. Keep unverified buttons off the transcript. | Open |
| H17 | Pitch, cents, and mix columns. The opcode bytes are unverified. | None. | Show the columns. Send nothing until the opcodes are known. | Open |
| H18 | Six offsets, displayed range −12..+12, stored as `LIST/TUNE`. The unit is unverified. | #459 is 1.75 semitones. | Show the range on the tuning card. Do not send 1.75 tuning messages. | Open |
| H19 | Open, Save As, bank, bundle, recent files, and the preset folder. File IO sends nothing. | #241 atomic save. #401 keeps the draft when a write fails. | Apply both. Containers are `WB2P`, `WB2K`, and `WB2B`. | Open. Offline Open and Save As for all three containers are implemented in #527. Recent files and the preset folder remain pending. |
| H20 | Copy, paste, revert, undo, redo, and select all. Whether paste sends `0x43` is unverified. | #448 adds Undo, Redo, and Revert. | Apply #448. Paste stays local. Select All is the list. | Open. Offline implementation in #525 and #528. |
| H21 | Local Help opens the bundled PDF. Online Help's URL was not recovered. About shows the 2013 credit. | #403 is our own help text. #404 omits Monkey and online services. | Apply both. Do not ship the vendor PDF or an unrecovered URL. | Open |
| H22 | `OnPrefs` returns immediately. Stored keys are `DontAsk`, `AltTuning`, `WindowPos`, `MRU`, and `LastDir`. | #410 drops startup Help. It does not define these keys. | No dialog. Window position stays in the shell. | Open |
| H23 | Device, version, interface, the #507 model label, and Rescan. | None. 1.75 identity is the 300/600 path. | Show the dialog. The picture stays a placeholder until #474. | Open |
| H24 | Invalid body or pickup, and a failed string-level read, use `EMDB`, `EMDP`, and `ESLG`. The producers were not opened. | None. | Session-log them only after a producer is traced. | Open |
| H25 | Extract all models is command 3. No English menu title was recovered. | None. | Leave it out. | Open |
| H26 | Static macOS evidence traces startup reads and fixed exit writes for `LastGuitarPresets.bun` and `AltTunings.dat`. `FactoryPresets.bun` is a startup input. | Owner answer 8 requires consent before exit writes. | Read the factory bundle locally. Ask before writing the other two on exit. | Factory preview, offline WBAT codec and consent-controlled exit publication implemented. Source-based synthetic acceptance. Original-app byte equivalence remains unverified. |
| H27 | A dated `.bun` name, labelled with the model or with `User`. Static Windows and macOS 2.15 evidence shows a local calendar, fixed English months and a 12-hour clock with lowercase `am` or `pm`. | #241: a new copy does not replace an existing file. | Apply #241. Use HD's name for the H13 file. | Offline H13 publication uses one host-local calendar snapshot and has deterministic clock fixtures (#527). Original runtime output is unobserved. |

### Startup and backup files (#529)

The local `FactoryPresets.bun` startup load and shared GUI and CLI preview
are covered by synthetic WB2B tests. The factory data stays local.
The owner accepted source-based synthetic verification for [#529 closure](https://github.com/guirossibrum/VariaxWorkbench/issues/529#issuecomment-7414734843).
Original-app WBAT byte equivalence remains unverified and is outside that
closure scope. Dated backup naming is tracked under #527.

- **Active state and consent.** The session reads a validated cached
  `LastGuitarPresets.bun` and an existing validated `AltTunings.dat`
  from its data folder. Missing sources are skipped unless an HD editor was
  opened, in which case its empty user tuning list is offered for saving. Factory
  preview and tab drafts have their own state. Quit asks for consent and
  leaves `DontAsk` unused.
- **Tuning collection.** The bounded codec reads `FORM/WBAT` with an exact
  12-byte `TINF` and ordered `LIST/TUNE` records. It accepts versions 2
  and above and retains both raw target words. In-memory encoding uses the
  original writer's version 2. A synthetic fixture derived from the static
  writer trace checks exact bytes, including two ordered tuning records
  with zero-prefixed, four-byte-padded name headers.
- **Fixed destinations.** After consent, the app attempts each available
  write independently in baseline-then-tuning order and displays both
  results. The baseline uses atomic non-overwriting creation. The app's
  tuning file uses checked atomic replacement, with a non-overwriting
  preserved original, under the [#534 owner decision](https://github.com/guirossibrum/VariaxWorkbench/issues/534#issuecomment-7504632790).
  Quit proceeds after acknowledgment with no retry or rollback.
- **Dated backup.** The shared H13 caller reads the host calendar using
  `time` and `localtime_r` on Unix and `GetLocalTime` on Windows.
  It uses atomic non-overwriting publication and reports clock errors as
  backup failures. The native route still needs an admitted upload transport.

Changed model names are red with an asterisk in the Pilot's Guide. That
marker is not its own action row. Question 3 asks which wording to use.

## Owner questions

1. Approve the wireframe and the region table on the design page.
2. Approve applying the cited decisions on H01, H05, H08, H09, H10, H11,
   H12, H13, H19, H20, H21, and H27.
3. Dirty list rows: the shared “Unsaved” and “Modified · not stored on
   device” wording from #410, or the original red name and asterisk?
4. Does the #512 first-launch dialog also list Workbench HD when that
   guitar is identified, beside the backup file Upload All already writes?
   #512 offers each verified family once, with progress and a result.
5. Progress Cancel: stop our worker and leave the guitar state unverified,
   until HD's cancel path is traced?
6. Short windows: keep these regions fixed and scroll, or reflow the way
   #415 does for the 1.75 tab?
7. Leave ping, sleep, Pitch FX device bytes, the invalid-model producers,
   and Extract all models out of the first build?
8. Write `LastGuitarPresets.bun` and `AltTunings.dat` when the app exits?
9. Leave `DontAsk` unused until its caller is known?
