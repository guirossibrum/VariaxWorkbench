# Shared Variax procedures (#245)

Use `line6_devices::family::variax::procedures` from the editor (#204/#205)
and Rig Check. The owner tool uses the same exchanges. The procedures
support a Variax 300/600 firmware 3.10 reached through the PODxt Live USB
guitar interface. Their tests use simulated links. Difference messages
have pending [hardware verification](../test-cards/variax-diff-listen-test-card.md).

## Open the session

Keep the rig lock from the verified attachment and identity through the
last read or return. Stop any Follow reader sharing the transport. Open
the correct bridge path and release the USB interface even when the
procedure returns early. Keep PODxt Live 3.01 identity verification
and the path-specific compile-time approval switches in the caller. Use the caller's
`run_if_unlocked` gates and a narrow `GatePolicy`; each request still
checks its operation. Stores need no backup since #470; owner-run test cards
name their own backup and restore steps.

| Procedure | Operation and result |
| --- | --- |
| `identify` | `VariaxIdentity`. Verifies firmware 3.10. Resends once immediately for an orphan tail or after two seconds for total silence. |
| `read_settings` | Identity plus `VariaxRead`. Performs the checked two-block metadata read with the same identity retry. |
| `read_buffer` | `VariaxRead`. Reads 34 spans of 32 words and one of 4. Malformed replies can be retried twice with 100 ms between attempts. The observer can save each complete raw reply. |
| `read_unmodified` | `VariaxPresetSwitch` plus `VariaxRead`. Reloads the requested saved preset by program change and reads its complete buffer. The selection remains on that preset. |
| `return_to_preset` | Same gates as `read_unmodified`. Reloads the starting preset and compares all 1,092 words with its saved snapshot, even after cancellation of an earlier operation. |

The caller tracks the selected preset and owns policy for unsaved edits.
Take a full starting snapshot and establish that it matches the saved
program before offering verified return. `pack` converts a full read into
the 3,276-byte Workbench image. `compare_image` reports the first differing
word and names the settings field where possible.

## Editor transactions (#405)

The editor and its matching CLI actions use `read_editor_buffer`,
`read_editor_patch`, `write::edit_editor` and the ACK-only
`write::store_editor_patch`. These follow the
[original message sequences](original-parity-history.md#editor-backups-and-read-backs-405).
The checked procedures below apply to hardware test tools.

## Offline checked library sweep (#33)

Workbench 1.75 `L6VariaxPatchManager.RequestDeviceBank` calls
`RequestDevicePatch` for each of five stored presets, sending a program
change followed by two `0x3C` metadata requests. `RequestBankName(-1)`
sends `0x6D` with the fifth slot selected. `L6PatchManager.RefreshBundle`
uses `BeginPatchBlockGet` and `EndPatchBlockGet` for DSP bypass and enable.
`L6EditorApp.RecallPatchAfterRefresh` handles normal working-buffer return.
`L6EditorApp.HandleAppException` closes on timeout, and
`L6VariaxDevice.OnClose` attempts to enable DSP. The exceptional stop and
release decisions are recorded under #399 and #434 in the
[approved deviations register](../original-parity-audit.md#approved-deviations-from-the-originals).
See the [original traffic and stop branches](original-parity-history.md#variax-librarian-task-evidence-399).

The selected suite covers the checked DSP-bypassed sweep and its editor
completion boundary. Synthetic transcripts assert the order and bytes of
every write, plus consumption of every scheduled reply fragment. Rust
checks include unique starting-preset matching, return read-back,
withholding partial libraries, and reporting DSP, session, bridge or USB
release failures. These are simulated checks. Original startup playback,
file-format suites, G5 full-program capture and physical behavior have
separate coverage.

The v1 transport baseline pins 17 distinct inputs from
`b94df13b4342bcc3642ce863e80e41c3533e51e8`. These include nine checked
sweep cases, five gate denials and three diagnostic transcripts.
Quiet and observed executions of the same transcript count once.
The fixed operation, exact write and reply bytes, reply packet boundaries,
failed write indices, cancellation after a specific preset count, and
denied gate form the comparison key. All 17 replay before the 143
additional inputs. The test asserts unique keys and a fivefold minimum.

| Additional checked sweep input | Verified read and return | Complete data with unverified return or release | Interrupted or refused |
| --- | ---: | ---: | ---: |
| Changed reply fragment boundaries | 40 | 0 | 0 |
| Missing bank name | 0 | 0 | 11 |
| Invalid bank-name ASCII | 0 | 0 | 12 |
| Cancellation between reads | 0 | 0 | 22 |
| Write failure during preset exchange | 0 | 0 | 27 |
| Return metadata mismatch | 0 | 4 | 0 |
| DSP, session or bridge cleanup failure after a missing bank name | 0 | 0 | 11 |
| Missing metadata span | 0 | 0 | 8 |
| Unterminated metadata span across all three attempts | 0 | 0 | 8 |
| Totals including baseline | 42 | 6 | 112 |

A second matrix drives the completion handler with a verified result, two
partial reads, two unverified returns, two release failures and a partial
read with both release failures. It crosses those results with current,
cancelled, stale, replaced-attachment and disconnected completions, each
with and without a previously published download. Of those 80 inputs, two
publish and 78 preserve the draft and any prior download. The existing
worker test also checks a disconnect queued in the same poll as completion.

Run the focused matrices from the repository root. Both print their case
counts and elapsed time. On failure the transport matrix names the input
and its zero-based write or preset position, when applicable. The editor
matrix identifies the arrival, read result and prior-library state.

```sh
cargo test --offline --locked --all-features --manifest-path crates/line6-devices/Cargo.toml checked_sweep_transport_baseline_and_matrix -- --nocapture
cargo test --offline --locked --all-features --lib checked_sweep_completion_matrix -- --nocapture
```

## Verify working-buffer edits

Render and validate each full candidate with `write::Program::new`.
For an unknown edit-buffer baseline use `BufferEdit::Full`. For a known
baseline and an ordinary parameter change use `BufferEdit::Difference`.
It sends contiguous runs in `0x3B`, waits for the reply and omits the old
checksum word from the payload. A successful full comparison checks every
word, including that unchanged checksum. Carry forward the exact returned
buffer image. For the Workbench alternate-tuning transition use
`BufferEdit::AlternateTuning` with the prior image, the transition rendered with
`HostOptions { muted: true, ..Default::default() }` and the final program
rendered with mute off. It sends the difference first
and the final `0x43` after the difference acknowledgement. See the
[wire contract](variax-write-transactions.md).

Call `send_buffer_verified` for the upload and full read-back. Its
after-send callback supplies the observer for raw replies. Keep
`VariaxEditBufferWrite` and `VariaxRead` available. For a deferred check, `send_buffer` supplies a predicted image and the
reply window still finishes before another send. Compare a fresh full read
before marking it verified. Treat an uncertain
difference as a lost baseline and finish cleanup before reopening the link.
There is no difference or full-write retry.

## Store and Sync (#205)

### Verify stores

Compile a checksum-valid full `Program`. The original selection and the
target are separate. Before a store preflight, confirm the target and
requested write or restore in the caller. `expected_stored_image` provides
the offline expected image, with words 767–770 set to `0310` and the
firmware checksum recomputed over words 0–1,090.

Use `store_and_reload` with `VariaxStoreRestore`, `VariaxPresetSwitch`
and `VariaxRead`. It sends `0x43`, waits 100 ms, attempts `0x61` once,
and finishes one 15-second confirmation wait. After `0x71`, it reloads the
target and compares the full image. For manual reselection, the lower-level
`store_verified` accepts a read-back callback which runs only after
acknowledgement. Use `return_to_preset` after safe outcomes if the starting
preset was elsewhere and its saved program still matches the snapshot.
A successful write to the starting slot replaces that snapshot.

| Result | Caller action |
| --- | --- |
| `Ok(())` | Report the verified target. Return and verify a different starting preset when needed. |
| `BeforeCommit` | The slot request was never attempted. A verified reload can discard a partial working-buffer upload. |
| `Verification` | Acknowledged with an unverified image. Stop the batch and report the verification error. |
| `SilentTimeout` | The procedure already notified the caller and paused for two minutes after normal session cleanup. Stop the batch and send no further commands. Ask the tester to check the guitar, use **Back up the Variax** in Workbench Device Check if it responds, and report the result with an exported Workbench session log. |
| `Unknown` | A slot request may have reached the guitar. Stop the batch and send no further commands. Report the unknown outcome. |

The wait checks cancellation on each poll. Cancellation before the slot request
leaves the store unattempted. Cancellation during the reply wait reports unknown
slot state and runs session cleanup. Once an acknowledgement is accepted, the
verified procedure finishes its read-back. A missing or ambiguous reply
never triggers a resend or program change. For unknown state, include
`spare_warning(target)` in the result. For example, do not store to slots
40–59 until spare 62 is known blank.

## Compatibility read (#271)

`line6_devices::family::variax::firmware_read::read_current_program` reads
a Variax 300/600 identity, current settings and the complete current buffer.
It returns the reported identity and a `FirmwareStatus` of `Verified310`
or `Unverified`. This status describes the firmware identity. Data from
another version is diagnostic and does not establish compatibility.

The caller needs the rig lock and the identity and read gates. The separate
`APPROVED_FIRMWARE_READ` switch controls availability in Rig Check builds. The procedure keeps the current
preset selected. Rig Check uses a separate approval for its evidence step
and practice replays in-memory replies through the same decoder. The
firmware 3.10 checks still apply to sends and stores.
