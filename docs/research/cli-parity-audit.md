# CLI parity audit

Audit date 2026-12-01. Base `844f7a76d7a9d15213eb419c57bbd9835bff68e7` (#512).
This page records the inventory and findings at the audit date. For current
commands, run `variax-workbench coverage` and see the [CLI coverage guide](../cli-coverage.md).
The recorder and its CLI rows were removed in [#702](https://github.com/guirossibrum/VariaxWorkbench/issues/702).

The offline inventory was produced with:

```sh
CARGO_TARGET_DIR=/home/grbrum/Documents/Code/VariaxWorkbench/target/shared-builds/grok-cli-audit \
  cargo run --offline --no-default-features --bin variax-workbench -- coverage
```

That command opens no device. It was run on `235dfc56`. `src/cli_actions`
is unchanged through this base, and the new `DeviceCheckAuxEvent` variants
are not inventory rows, so the counts still describe this head. The
registry is descriptive and cannot unlock a gate. #512 is included in the
path comparison below.

## Inventory at the audit revision

1021 rows: 912 implemented, 56 pending, 50 exempt, 3 catalogue only.
The owner approved the 50 exemptions on 2026-11-29
([#316 comment](https://github.com/guirossibrum/VariaxWorkbench/issues/316#issuecomment-7258731876)):
13 desktop gestures on #366 and 37 catalogue capabilities on #372.

| Family | Pending | Exempt | Catalogue only |
| --- | ---: | ---: | ---: |
| Shell | 3 | 7 | 0 |
| Device Check | 0 | 0 | 0 |
| Variax | 5 | 11 | 1 |
| PODxt | 6 | 9 | 2 |
| HD500X | 10 | 7 | 0 |
| Recording | 0 | 0 | 0 |
| Rig Check | 0 | 0 | 0 |
| Workbench HD | 16 | 7 | 0 |
| JTV-69 | 16 | 7 | 0 |
| Shared log wrappers | 0 | 2 | 0 |

Shell pending, all #316 device reads: `OpenConnectedEditors`,
`HideSyncProgress`, `CloseSyncProgress`. `ShowSyncProgress` is implemented
as `device download`. Shell exempt #366: `Home`, `EditOffline`,
`OfflineMenu`, `ToolsMenu`, `Control::ShellCommand`, `UiAction::ShellCommand`.
`UiAction::Button` is the other shared wrapper.

Device Check, Recording, and Rig Check have no pending, exempt, or
catalogue-only rows. Rig Check is two implemented rows per catalogue step
(`rig-check practice` and `rig-check run`).

Variax pending: `OpenGuitarMenu` (#316 device reads); `SelectRecordRoute`,
`StartAudioCapture`, `StopAudioCapture`, `OpenAudioStream` (#372).
Exempt #366: `FrontPickup`, `CopyFollowError`, `OpenModelMenu`,
`OpenLibraryMenu`, `OpenSlotMenu`, `Acknowledge`. Exempt #372:
`OpenPodPreset`, `EditPodPreset`, `InspectOfflineDeviceDescriptor`,
`FlashFirmware`, `ResetDevice`, `InstallModule`, `TransformOfflineRecord`.
Catalogue only: `ReadInstalledUsbComponent` (no separate USB component).

PODxt metadata changes apply as typed and map to `podxt edit --metadata`.
PODxt pending: `DiscardTextDraft` for remaining staged text (#316 offline session); offline-file
`mod-p5` and `delay-p5` (#369); `StartAudioCapture`, `StopAudioCapture`,
`OpenAudioStream` (#372). The matching staged-or-live rows are implemented
as `device edit`. PODxt exempt #372: `OpenGuitarPreset`, `OpenGuitarBank`,
`SaveGuitarCopy`, `ApplyFamilyMath`, `InspectOfflineDeviceDescriptor`,
`FlashFirmware`, `ResetDevice`, `InstallModule`, `TransformOfflineRecord`.
Catalogue only: `ReadInstalledUsbComponent` (unknown, #20) and `BindDriver`
(Device Check inspects the existing binding and does not install it).

HD500X pending #372: `SelectRecordRoute`, `StartAudioCapture`,
`StopAudioCapture`, `OpenAudioStream`, `SendControl`. Pending #316:
`ReadInstalledUsbComponent`, `EnumerateUsb`, `OpenMidi`, `BindDriver`
(device reads) and `SwitchBank` (recall). HD500X exempt #372:
`OpenGuitarPreset`, `OpenGuitarBank`, `SaveGuitarCopy`, `ApplyFamilyMath`,
`FlashFirmware`, `ResetDevice`, `InstallModule`.

Workbench HD and JTV-69 are catalogue-only families. Each family row and
every non-exempt operation is pending #372. Their seven exemptions match
the Variax #372 set (`OpenPodPreset` through `TransformOfflineRecord`).

## What was compared

Implemented rows share a few commands. This pass compared those command
functions with the desktop handlers for backup, Follow, live edit, Sync,
store, recall, tuner, and the features named below. It did not open all
912 rows one by one. Rows that only encode a PODxt knob still go through
`podxt edit` offline or `direct::Transaction::send` on `device edit-session`.
That send uses `shared::audition::audition`.

## Divergences observed at the audit revision

**Alternate Tuning (#459).** `VariaxEditor::live_control_changed` returns
`Action::Automatic` / `LiveStage::Admission` / `Disposition::NoOp` when a
tuning-value edit happens while tuning is disabled. CLI `variax live-edit`
is `VariaxLiveEdit::send` → `workflow/variax_live.rs` `run`. That function
uploads whenever the model bytes differ. It calls `prepare_send` and
`Previous::new`, which sets a muted transition only when the enable bit
itself changes. It never calls `live_control_changed`. Live history has the
same gap: `VariaxEditor::restore_live_history` skips the send when
`same_except_disabled_tuning_values` is true. `VariaxDocument::restore_live_history`
sends whenever the selected bytes differ.

**First-connection backup (#470, #512).** `gui.rs` `startup_backup_choices`
offers every verified family that `startup_backup_decided` has not recorded.
One dialog can back up Variax and PODxt together. Checkbox changes log
`StartupSelection`. Back up and Skip call `remember_startup_backup_offer`
and log `StartupChoice`. A yes then opens the folder picker and shows live
progress. The CLI records `StartupChoice` only from `device backup FAMILY
--skip` (accepted false) or after a successful backup (accepted true) in
`cli_device.rs` `run_device`. It never logs `StartupOffer` or
`StartupSelection`, and it does not ask on the first connection. Store and
Sync do not call `startup_backup_decided`.

**Undo on a library (#448).** Both call `EditorDocument::restore`. The GUI
`VariaxEditor::apply_history` passes `preserve_selection` when
`library_origin` is set, and `history_action` blocks while the editor is
busy. CLI `VariaxDocument::restore_history` always passes `false` for an
offline undo, so the selection moves with the history step. The shell tab
stubs `undo` / `redo` are empty; the real editor undo is this document path.
The inventory rows already point at `session`.

**PODxt channel copies (#452, #453).** `session_patch::SlotSync::selection`
is what the GUI uses. `select_channel` sends the edit buffer when the slot
is unsynchronized and otherwise program-changes. `select_physical_draft`
does the same for hardware Follow and logs `ReplaySessionDraft`. CLI
`device recall` (`workflow/recall.rs` `recall_on`) always calls
`podxt::select_channel`. PODxt `device follow` only runs
`podxt::read_live_tracking_reply`. `device edit-session` can
`replay-draft` and `mark_unsynchronized`, and that row is implemented, but
it does not choose the send from `slot_sync` when the channel changes.
Variax Follow does use `slot_sync` (`workflow/stream/replay.rs`
`prepare_document`).

**Librarian audition cancel (#463).** GUI `try_librarian_audition` starts
`Action::LibrarianAudition { restore }` and restores the retained buffer.
CLI `VariaxLiveEdit::request` sets `restore` for `audition --cancel`, and
`run` logs `Dialog::UnsavedChanges` / `Decision::Cancel`. `workflow/variax_live.rs`
`run` keeps `Previous` only for `Mode::Automatic`, so the cancel still
full-sends the open document with `previous` empty. The `restore` flag is
not passed into `run_native`.

**Variax Follow (#469).** The CLI and the GUI share `slot_sync` for
`SelectionSource::Hardware`, `prepare_send`, `BufferWrite`,
`FOLLOW_DRAFT_SETTLE`, and `PreparedSend::send_connected`. CLI `replay::send`
logs `EditorAction::Selection` with `old: None`. GUI `record_selection`
fills `old` from the document. GUI `follow_physical_selection` asks before
adopting a dirty parked library. The CLI requires `--confirm` first and
takes `--backup` or downloads a baseline. That download drops progress
(`|_| {}` in `download_baseline`).

## Aligned paths

Library backup progress matches after #512. `workflow/backup.rs` `read`
passes the same callback into `read_full_variax_on`, `read_variax_on`, and
`read_podxt_library`. `Native::backup_progress` prints those lines on stderr,
including "Reading 60 programs…" and "Full program N of 60…". The command
still prints `capture.summary()`. The GUI shows the same lines in
`show_backup_feedback`.

Sync and bank-name stores share `sync_with_playback` and
`bank_name_store_refusal` (`workflow/variax_sync.rs` `run` prints notices
on stderr). String Volume shares `with_editor_dialog`, `StringVolumePolicy`,
and `Gate::StoreRestore`. PODxt store shares `store_tone_cancellable`.
Tuner shares `read_live_tracking_reply` with `ReadCommand::Tuner`; the CLI
prints pitch events, and `--analog` only adds a `TunerView` log line.
Live sends share `prepare_send`, `shared::audition::audition`, and
`send_edits`. A one-shot CLI command uses `edit_editor` (`send_on`). The
desktop editor uses `edit_editor_connected` on the session it already holds.

#455 is chrome in `editor_chrome.rs`. It adds no action. #451 uses one id,
`device_probe::VARIAX_USB_INTERFACE` `(0x0e41, 0x534d)`, in `cli_device.rs`,
`app/registry.rs`, and `app/detection/mod.rs`.

## Proposed fixes

Each item is 30–60 minutes. These are proposals only.

1. **Apply the disabled Alternate Tuning gate on CLI live edit and live history.**
   `variax live-edit` and live `undo|redo|revert-to-original` use the same
   disabled-tuning check as `live_control_changed`. A disabled-tuning-only
   change logs Admission / NoOp and sends nothing. Enabling tuning still
   uploads the whole program. Offline test. About 45 minutes.

2. **Offer the first-connection library backup on the CLI.**
   The first verified Variax or PODxt connection checks
   `startup_backup_decided`, logs `StartupOffer`, and accepts a per-family
   choice through `remember_startup_backup_offer`. Checkbox changes log
   `StartupSelection`. Skip and backup log `StartupChoice`. A later command
   stays quiet. Offline test. About 60 minutes.

3. **Keep the selected library slot when the CLI undoes a Variax edit.**
   Offline session undo, redo, and revert on a library tab call
   `EditorDocument::restore` with `preserve_selection` true. Offline test.
   About 30 minutes.

4. **Choose the PODxt send with SlotSync.**
   A channel change in `device edit-session`, and PODxt `device follow`
   when a draft file is supplied, use `SlotSync::selection`. An
   unsynchronized slot sends the edit buffer and logs `ReplaySessionDraft`.
   A synchronized slot program-changes. `device recall` without a draft
   stays a program change. Offline test. About 60 minutes.

5. **Restore the retained guitar buffer when a CLI audition is cancelled.**
   `variax library audition --cancel --yes --confirm` sends the
   pre-audition baseline. The log matches `LibrarianAudition { restore: true }`.
   Offline test of the prepared send. About 45 minutes.

6. **Match Variax Follow's save question and selection log.**
   Follow with a dirty draft and no `--backup` asks the same save-or-cancel
   choice as `follow_physical_selection` before replay. `replay::send` logs
   the previous selection, and baseline download progress is printed.
   Offline test. About 45 minutes.
