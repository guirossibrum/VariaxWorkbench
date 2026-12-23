# Rig Check device-message coverage

The app's editor and Device Check use the same protocol families as the
steps below. The checks exercise the wire path and read-back. The control
checks sample ordinary and compound controls, and the model upload checks
exercise full program payloads.

| App operation | Shared device exchange | Rig Check |
| --- | --- | --- |
| Variax editor Get Edit Buffer | Identity and 35 bounded current-buffer reads | 3.1, 3.3 |
| Variax full live send or manual Send | Validated full `43` upload and full read-back | 4.2, 4.3 |
| Variax live difference | `3B`, acknowledgement, full read-back with retained checksum | 4.4 |
| Variax alternate-tuning Enable transition | Muted `3B`, acknowledgement, unmuted `43`, full read-back | 4.5 |
| Variax Write to device (including Paste staged for Sync) | `43`, 100 ms, one `61`, one acknowledgement wait and verified reload | 5.1, 5.3 |
| Variax Read unmodified / Sync revert | The editor selects the preset and reads two metadata spans, following Workbench 1.75. The diagnostic selects a preset, compares a full program with the backup and verifies the return. | 3.5 |
| Variax Sync batch store | Two verified slot writes with the same shared store-and-reload operation, then verified return | 5.4 |
| Variax bank-name store | Writes the selected bank’s original name once with `6C` and verifies it with `6D` | 5.5 |
| Variax String Volume preview and RAM restore | Verifies a six-word RAM backup, previews with `54`, then restores and checks the original six words with `57` | 4.9 |
| Variax String Volume persistent store and DSP bypass | `56` store and `4C` bypass and restore | Separate starting-state research in [#688](https://github.com/guirossibrum/VariaxWorkbench/issues/688) |
| Variax Refresh library and Device Check Variax backup | Shared selection and return sweep, split metadata, twelve `6D` bank names and optional 35-chunk full programs | 3.4 |
| Variax identity, settings read and unverified-firmware evidence | Universal identity with bridge retry, two metadata blocks, or the separately gated evidence read | 3.1, 3.2, 3.7 |
| Variax Follow volume, tone, selector and VDI status | Shared Follow session and decoded CC 7, CC 79, program changes and connection notices | 6.1, 7.1, 7.2 |
| PODxt editor Get, current tone, packs and global values | Universal identity, edit-buffer read, playing-channel query, installed packs, global query | 2.1, 2.2, 2.6 |
| PODxt editor control edits and Undo, Device Check Try | Shared controller messages and read-backs, including ordinary CC and paired tempo values | 4.1 |
| PODxt editor and Tone Locker whole-tone Send | Complete `03 74` payload into the playing buffer and exact read-back | 4.6 |
| PODxt editor and Device Check channel recall | Program change with starting and saved-tone checks | 4.7 |
| PODxt editor and Tone Locker Save | Addressed tone frame and commit, one receipt wait, stored read-back | 5.2 |
| PODxt editor and Device Check library reads and backup | Current and addressed reads of tone channels, amp setups and FX setups | 2.2, 2.3, 2.5, 2.6 |
| PODxt editor Follow | Shared Follow decodes channel and controller updates, then re-reads a named channel | 7.3–7.5 |
| PODxt tuner | Tuner-mode CC on/off and global note and deviation polls | 4.8 |
| USB/driver verification, claim, release and re-attach | Read-only USB discovery, Rig Check claim/release and driver-binding check, verified identity after VDI replug | 0.2, 1.1, 1.2, 6.1, 6.2 |

Tone Locker file changes have no device traffic. Its store API accepts tone
channels. The app reads amp and FX setups and has no setup-store action.
Incoming clip, DSP and queue notices need no separate outgoing request.
The device-owned `0x44` probe, bank rename, and firmware update are outside
the app. CC 84 alternate-tuning override has no confirmed physical action
for a guided step yet.

The normal run performs reads and guided checks before live edits and
saves. A failed step disables later live edits and stores. A skipped or
otherwise unpassed earlier step also disables saves. A compatibility check skipped
automatically on tested firmware permits later steps to proceed. If a
store outcome is unknown, Rig Check ends with USB release only.


## Comparison severity

| Comparison | Severity |
| --- | --- |
| Computer engine output against a reference, including Windows or Mac differences | REPORT with every differing word |
| PODxt reported starting channel against its stored tone and Variax captured working program against the identified stored slot | REPORT for unsaved changes. Step 6.2 verifies the captured buffers. |
| USB rig identity, required firmware, malformed messages and unresolved checksum or missing replies | STOP. An absent device or a recognized alternate firmware follows its compatibility route. |
| Repeated stored reads, backup preflight, post-send and post-store read-back, switch-back, and restored buffer | STOP if the expected data or state differs |
| Physical Follow target, return and controller read-back | STOP on an unverified or wrong result |
| Device display mismatches entered through Different | STOP |
| Live pedal or tone-position changes in comparisons that admit them | INFO |
| Retried reply damage that recovered | INFO in the technical details |
| Store acknowledgement timeout or unknown stored state | STOP and USB release only |

**Show technical details** displays expected and actual hex, the XOR, the number
of differing bits, retries, missing bytes in retried replies and message counts.
Real runs save raw evidence by default in the report's companion folder.

### Practice verification and owner evidence

- **STOP:** Change two bytes of the simulated stored channel 1A between
  steps 2.3 and 2.5. The completed text and JSON report retain the original
  failure, both controls, expected and actual bytes, XOR and bit counts.
  Steps 4.1–4.8 and 5.1–5.4 remain read-only with no write prompts or traffic
  from those steps, even though the final guard completes.
- **REPORT / INFO:** On a separate practice run, a starting unsaved control
  edit is listed under Differences to review and a live pedal-position
  change appears in the technical details. Step 2.5 passes, both families
  can edit and save, and step 6.2 verifies the restored starting edit.
  The existing 0.3 reference test separately verifies that a renderer
  REPORT permits a later save.
- **Variax position exception:** In full-program checks that allow a
  moving knob, only metadata bytes 61–63 are eligible for INFO. In the
  big-endian program these are word 871 bits 15–0 and word 872 bits 23–16.
  The saved-tone flag and first trim byte in word 872 still participate
  in the comparison. A word with both live and other changes retains its
  full expected value, actual value, XOR and field names in the content
  result. Before allowing a position exception, Rig Check verifies word
  1,091 of each input against the low 24 bits of the firmware sum of
  words 0–1,090. A bad checksum is STOP. A changed, valid checksum is
  INFO only when the rest of the difference is live position. Exact
  `0x3B` edit read-backs still compare the known retained checksum.
  [Firmware layout and evidence](../research/firmware-variax-dispatch.md#full-buffer-0x3c-read)
- **Variax practice and recovery:** A valid position change in a guided
  recall permits later writes. The simulated mixed position, saved-mode
  and trim mismatch keeps its bit details in the report and blocks later
  edits and saves. The same checksum and position rules apply to
  program matching and crash-recovery hashes. Older Variax recovery
  hashes discarded neighboring fields and cannot verify recovery. Rig
  Check leaves the old state file available and refuses automatic recovery
  from it before selecting a preset. The historical #236 files confirm
  the layout and checksum on 60 programs. They do not establish whether
  the firmware refreshes the checksum during physical knob movement.
- **Owner evidence still needed:** A report and companion evidence from
  the current build on the rig, showing restored starting edits at 6.2
  and live-position changes that did not prevent otherwise eligible
  steps. Cross-platform diagnosis needs reports from the platforms under
  comparison. The STOP regression uses a seeded mismatch in practice.
  If a mismatch occurs during a hardware test, retain the original
  failure, the raw evidence already captured, and the later refusal
  reasons.


## Starting-state preconditions

| Checks | Starting state and outcome |
| --- | --- |
| 0.3, 4.3–4.5, 5.3 | Model-dependent checks use the bundled library by default. They skip when the selected data is missing. The own-byte upload and saves remain available. An audition model must match its reference. |
| 4.4, 5.3 | Lower trim by 6 dB when it fits. Raise it by 6 dB near the minimum. A preset whose affected words cannot be reproduced skips the edit. |
| 4.5 | Test a different low-string tuning when tuning is already on. Acoustic presets and sitar skip. |
| 4.1 | Stomp toggles from either state. Drive moves away from the upper limit. Tempo outside the editable range skips only the tempo comparison. |
| 2.3, 2.5 | Read 1A by address independently of the playing channel, then compare it against the full backup. |
| 2.2, 2.5, 3.3–3.5, 4.6–4.7, 6.2, 7.1, 7.3 | Use the reported or identified starting state and verified backups. Other selections are derived from the starting slot. Captured unsaved edits are restored and verified. |
| 5.1, 5.3, 5.4 | Flash 40–59 skips while spare 62 cannot be verified. A store that would change the backup when the firmware stamps it also skips. |
| All device paths | Keep the verified attachment, firmware, gate and backup requirements. Checksum violations, bad read-backs and uncertain stores still stop writes. |
