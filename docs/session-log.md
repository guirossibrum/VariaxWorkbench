# Workbench session log

Workbench writes one local JSON Lines file per desktop session under the configured application data folder. Each line carries the schema version, Unix timestamp in milliseconds, application version, build, revision, severity, platform, endpoint and event category. Every line also carries an opaque session ID. Related events share a process-local operation ID. A distinct child phase names its immediate parent operation. When a connection outcome has typed causal evidence from a different operation, it names that operation separately. A Variax reuse outcome can reference a completed live fetch only within the same log session. Package builds use the pinned source revision. Local builds record the Git checkout's commit when available.

| Platform | Log folder |
| --- | --- |
| Linux with an absolute `XDG_DATA_HOME` | `$XDG_DATA_HOME/variax-workbench/logs/` |
| Linux otherwise | `$HOME/.local/share/variax-workbench/logs/` |
| macOS | `$HOME/Library/Application Support/VariaxWorkbench/logs/` |
| Windows | `%LOCALAPPDATA%\VariaxWorkbench\logs\` |

The file name is `workbench-session-<20-digit Unix milliseconds>-<unique suffix>.jsonl`. A supplied `--data-dir` takes precedence over the absolute `VARIAX_WORKBENCH_DATA_DIR` override and the platform defaults. The log folder is `logs/` under that root. If Workbench cannot resolve or write the folder, logging is unavailable and Workbench can continue.

In Workbench, open **Help → Diagnostics** to see the current file, log folder, active minimum level and sink status. **Open log folder** opens the folder in the system file manager. **Export session log…** uses the app's save picker to copy the current log while Workbench stays open. Choose a new file name if one already exists. The panel shows canceled, completed and failed exports. Rig Check reports and exports have their own locations.

Development and local owner builds record TRACE, DEBUG, INFO, WARN, ERROR and CRITICAL, including optimized owner builds. The public package profile records WARN, ERROR and CRITICAL. Local owner delivery selects TRACE on Linux and macOS USB and on Windows GNU offline. A combined delivery that reuses a hosted Windows distribution package inherits that package's WARN level.

The worker queues up to 1,024 messages in order. TRACE and DEBUG records can occupy up to 768 slots, leaving at least 256 slots available to INFO and above or to export and shutdown requests. Connection retry scheduling and verification wait, successful Variax preflight, sweep and preset return, Variax identity sends, and successful checked release use INFO. The worker periodically writes a `queue_overflow` record with the total `dropped` and the counts in `dropped_by_severity`. A queue filled with higher-severity traffic can still lose records. Each file is capped at 4 MiB. Its final 64 KiB are reserved for WARN and above when ordinary records reach the limit. Workbench keeps eight recent sessions and protects files that active writers still hold open. More than eight concurrent processes can temporarily exceed the history count. An export is an explicit, non-overwriting copy to a user-selected destination. Records contain typed facts such as device family, action, disposition, duration and bounded control comparisons. The schema excludes free-form device errors, paths, preset names, serial numbers and raw preset or transport data. Workbench does not upload logs.

## Connection events

Automatic inventory scans, attachment decisions, identity workers, and startup library attempts descend from a launch operation. A recoverable silent or incomplete identity result withdraws verification. VDI notices and upstream USB inventory changes provide separate detach evidence. The shell records the next startup sweep attempt and its delay after the existing checked result allows a retry. A Follow miss can parent the next verification attempt. Open editor carries the same operation as its UI event and reports whether progress was dismissed or stayed available in the background.

Session sends, poll results and reply waits include the route class, request kind and exchange sequence when available. One terminal poll record describes each received packet, with a reply kind when a frame completed. A packet containing several completed frames records the bounded multiple-frame kind. Shared opens and checked finishes report their own outcomes. A passive listener omits idle polling which has no active request. No record contains packet data, device paths, device identities or preset names. Existing gate and transport code decides when to send, pause, retry and release.

Scoped transport observations add the typed route and logical request and reply kinds to the existing stage, outcome and duration. A request sequence identifies an exchange without exposing its bytes. A poll containing several assembled frames reports one packet outcome with reply kind `Multiple`. Request-free idle polls without packets are suppressed. Variax protocol phases carry a separate bounded `variax` object with family operation, reply, reason, retry, ordinal, preset slot and sweep counts where available.

### Build 591 paired shell regression

The Linux all-features headless fixture runs Workbench's normal shell with
scripted PODxt and Variax links. The two-process regression reads each process's JSONL from
the same data directory. Each launch must start its own session and acquire a
fresh library. Within a launch, the regression requires one startup operation,
distinct child attempts, two incomplete preflight retries with reasons, a
checked preset return and release before publication, verification loss,
Follow waiting and resuming on recheck, a real detach in the fixture, and
verified RAM reuse linked to the original fetch. It checks release when
another action takes the rig and refuses protected-severity drops. Assertion
diagnostics name the #324 discovery and #327 editor producers responsible for
the records.

## Coverage

| Area | Recorded now | Coverage pending |
| --- | --- | --- |
| Buttons | The HD500X, PODxt, Workbench, Device Check and Rig Check decision inventories below | Other family editor controls and remaining Rig Check interactions |
| Switches | Shared tuning Enable and Lock and pickup enable, HD500X effect enable offline and individually identified PODxt Live, staged and file stage switches | Other switches and toggles in the family editors and tools |
| Dials and sliders | Shared tuning fields and neck slider, pickup position and angle, tuner display choice, HD500X slot, index and parameter sliders and individually identified PODxt Live, staged and file stage dials and choices. Live batches correlate queued values, coalescing, dispatch and checked outcomes | Other editor dials and sliders |
| Device | Device Check consent and stage lifecycle, backup and tone consent, picker, workers and checked release, Variax step 3, and Workbench's automatic Linux/macOS detection and startup operations. Shared Session and checked native transport boundaries supply bounded exchange and cleanup events where the caller installs a trace | Individual USB transfers, optional WinMM candidate diagnostics, remaining Rig Check device operations and owner-run native acceptance. Rig Check coverage is listed below |
| PODxt editor and family | Checked and covered-cache recall, current-tone reads, Live entry, Follow, staged Apply and Undo, draft replay, tuner, tone bank and full library, diagnostics reads, and Store. Editor operations correlate typed exchanges and the available route or checked release evidence | Native owner verification and packaged acceptance |

PODxt recall records zero-based Program Change indices. The addressed path records saved-slot evidence from the checked link. A mismatch can include a name-change flag, bounded CC numbers and values with their classification, and opaque offsets with XOR masks. The editor records device-buffer draft provenance after checked release and before attempting continuation. On a retained Linux or macOS receiver, recall records verified cached-slot evidence after channel and edited-state confirmation on that receiver. The separate `retained_route` evidence records the decision to leave the receiver open. If a proposed cache becomes unusable before selection, `cache_unavailable` precedes checked addressed-slot evidence. The correlation contains one Program Change and four global queries. A successful retained selection keeps the descriptor open, so it has no checked-release record. Preset names and draft bytes stay in the editor. Live control values use the existing PODxt encoding and report the verified value after release. Repeated input for an identical pending value adds no queue event.

### Shared widget action inventory

Shared widget events use TRACE, `category: "ui"`, `control: "shared_widget"` and
`action.kind: "shared_widget"`. The action carries the fixed `id`, the
`gesture` and `input` from the acted-on widget. A pointer hit or captured drag
identifies pointer input. A focused activation, an unambiguous numeric commit,
or a consumed tuner navigation key identifies keyboard input. Ambiguous
focus-loss commits use `other`. Strings use the editor's low-to-high index
(`one` is index 0). Pickups are `first` and `second`.

| Surface | Action IDs | Old and new values |
| --- | --- | --- |
| Alternate-tuning buttons | `tuning_presets`, `tuning_reset`, `tuning_flatten`, `tuning_sharpen` | Command only |
| Alternate-tuning switches | `tuning_enable`, `tuning_mix_lock` | Booleans |
| Alternate-tuning input | `tuning_shift_field`, `tuning_shift_lane`, `tuning_mix`, `tuning_detune` | A string plus semitones (−12 to 12), mix (0 to 1), or cents (−100 to 100) |
| Body and pickup selection | `body_select`, `pickup_select` | Command and pickup when applicable |
| Pickup enable and position | `pickup_enable`, `pickup_position`, `pickup_angle` | A pickup plus a boolean, inches (0.1 to 9.5), or degrees (−45 to 45) |
| Tuner view | `tuner_view` | `digital` or `analog` |

Tuning and body records describe accepted widget proposals. The family editor
still applies its own edit and device admission rules. During a drag, each
distinct proposal compares to the preceding one. An out-of-domain stored
numeric value is serialized as null when the user proposes a valid replacement.
A tuner choice is applied to the running view. Its record is failed if saving
the view preference fails. Repaints, disabled controls, unchanged proposals,
focus navigation without a value change, abandoned or invalid numeric entry,
and drag bookkeeping add no records.

For family-owned actions, `ui::interaction::button_input` classifies an
activated response and `Switch::show`, `Selector::show`, `Knob::show`, and
`ui::interaction::slider` expose old/new values and provenance. The selector
reports the chosen item's input and finite option index. The chain block reports
the LED's switch separately from its artwork response, and the shared dialog
returns provenance for the selected button or dismissal. These seams return
interaction data to the owner without creating a second log event. Shell-owned
connection intents and editor-owned tuner Stop/Dismiss keep their command
records. Connection retries, device stages and checked operation outcomes
continue to use their own lifecycle records.

### HD500X offline editor action inventory

HD500X actions use TRACE and endpoint `hd500x`, with the `hd500x_editor`
control and action kind. Input identifies the acting pointer or keyboard
widget. `other` covers ambiguous focus loss and calls delegated by the shell.
File records use one operation ID from request through picker response and,
when a path was selected, the file operation's completion. The shared shell
records toolbar and shortcut provenance for Open, Save and Save As. Both
shell save routes ask the HD500X editor to save a new copy.

| Surface | Recorded actions and values |
| --- | --- |
| Files and close | Open HD Edit file, Save copy, Save copy and continue closing, Keep editing and Discard unsaved. Picker cancellation, copy collision, read/write failure and success have typed dispositions. A delegated save without a selected file is blocked. |
| Library | Select a session-local entry by ordinal, change the bundle setlist (0–7) and preset index (0–63), and extract a child as a separate library entry. |
| Effect and model | Adjust FX slot (0–7), enable or disable its effect, expand or collapse reverb defaults, open target menus, and select and apply the admitted distortion, dynamics, reverb and fixed replacement models. Model IDs come from the admitted catalog. |
| Parameters | Open and select recovered type-1, mapped type-1 and numeric controls by catalog index. Log staged percentage (0–100) or the integer within that parameter's editor bounds, and record the result of Apply separately. |
| Staged menus | Open the type-8, 9, 10, 11, 12, 13 and 19 menus and stage an admitted option by ordinal. Record Apply, Discard and Keep editing on the editor or close-dialog surface, with the FX slot and admitted model and key. Unknown imported values use null. |

A repeated selection or successful Apply that leaves the edited file unchanged
is a no-op. Activations carry one disposition. A slider drag uses one operation
ID for its distinct value changes. Idle frames, disabled options, unchanged
slider values, and automatic resets on a context change add no control events.
The action payloads omit file and preset names, paths, text, and opaque bytes.

Headless Workbench frames check pointer and keyboard input, drag correlation,
disabled options, close decisions, picker outcomes, and identical saved bytes
at TRACE and WARN with zero fake device calls. The HD500X editor has no device
route. Native picker and package acceptance remain part of #320.

### Workbench shell action inventory

Shell events use TRACE, `category: "ui"`, `control: "shell_command"`, and an action object with `kind: "shell_command"`, a fixed `id` from the table, and `input` of `button`, `shortcut`, `window`, or `dialog`. Button means activation of a rendered control, including keyboard activation through egui. Shortcut means a recognized shell keyboard command. Window identifies a close control or a native close request. Dialog identifies a modal dismissal or a close cancellation returned by the editor. Single-family actions use the typed endpoint where known. General and multi-editor commands use `workbench`.

| Surface | Action IDs |
| --- | --- |
| File toolbar and shortcuts | `open_in_editor`, `open_file` (Open in new tab or shortcut routing to the global picker), `save`, `save_as`, `save_copy`, `undo`, `redo` |
| Shell navigation and close | `home`, `select_tab`, `close_tab`, `quit`, `cancel_close` (the editor close prompt returns cancellation) |
| Offline entry | `open_file` (Home), `offline_menu`, `new_offline_tab` (menu or Home card), `edit_offline`, `open_offline_editor` (connection screen) |
| Home and connection rows | `open_connected_editor` (Home or startup), `open_connected_editors`, `allow_download`, `skip_download`, `cancel_download`, `retry_download` |
| Detection and progress | `detect_devices`, `confirm_detection`, `retry_guitar`, `confirm_guitar_recovery`, `cancel_editor_read`, `show_sync_progress`, `hide_sync_progress`, `close_sync_progress` |
| Help and tools | `help`, `diagnostics`, `open_log_folder`, `export_session_log`, `tools_menu`, `open_device_check`, `open_recording` |

Accepted means the shell routed or admitted the command. Applied means it observed the local change, such as opening a tab or changing progress visibility. Blocked means the shell recognized the action but existing admission rules prevented it. Queued, cancelled and failed capture the observed admission, cancellation or local failure. Shell-owned picker completions reuse the invoking operation ID and input. A selected path for a delegated action counts as accepted at the picker boundary. Editor save and async export results have their own handling. For global file open, the shell records whether it opened a tab or encountered an error. Editor dialogs that open a picker later and underlying family and transport events have their own operation boundaries.

No widget labels, document names, tab or attachment identifiers, paths, free-form errors, input text or key codes are serialized. Automatic discovery uses connection events. Automatic entrance to Workbench, timed dismissal and repainting produce no shell command events. Disabled widgets that suppress activation produce no records. Other family modal choices, recording controls and additional native transport outcomes remain pending.

### Normal Device Check action inventory

The shell's Tools menu records `open_device_check`. Within the Device Check window, TRACE UI events use `control: "device_check"` and an action with `kind: "device_check"`. The stage IDs are `usb_recognition`, `identification`, `settings_read` and `change_check`. Only an activated control that reaches dispatch can record intent.

| Action ID | Recorded outcomes |
| --- | --- |
| `consent` | Yes is queued when the stage is dispatched, or failed if the worker cannot start. No is cancelled. The record includes the step and choice. |
| `close` | Applied when the window closes immediately, with the pending consent stage if there is one. Queued when the running step must finish before closing. |
| `restart` | Applied when Device Check resets, blocked when a report is required first, and queued when step 1 is running. The record includes the pending or running stage when present. |
| `copy_report` | Applied when the detailed report is sent to the clipboard. |
| `save_report` | Queued on picker admission, then applied on successful save, failed on save error, or cancelled on picker dismissal or if closing Device Check discards its pending result. The `restart` flag identifies the combined save-and-restart choice. |

A dispatched stage records `category: "device_check_stage"`, a TRACE `started` phase and one `completed` phase after the worker returns and the existing checked cleanup finishes. Completion carries the bounded stage status, with passed at INFO and stopped at WARN. Consent, the lifecycle pair and any running-window close or restart share an operation ID. The completion describes the original stage even when the window closes or resets immediately afterward. Save picker admission and its outcome share a separate operation ID. Closing the window withdraws pending consent, and quitting during a stage uses the shell's Quit action and preserves any stage completion.

The records omit stage detail strings, report text, paths, device identity, settings and transport payloads. Repaints, disabled widgets and rejected repeat input create no events. Headless frames exercise separate stage Yes and No choices, held-worker close and restart, and report picker success, failure, cancellation and discard. Fake backends verify zero added device requests. Rig Check and other native transport remain separate coverage.

### Device Check backups and tone actions

The `device_check_aux` category identifies Variax backup, Variax full backup,
PODxt backup, Try current tone, and Play saved tone. Consent and folder picker
admission, selection, cancellation, and discard share one operation ID.
The worker uses a child operation. Its start, observed logical exchanges,
checked interface or descriptor release, and completion share the child ID.
When an open fails before acquiring a link, no release is reported. Paths,
typed-in channel labels, backup metadata, and device or release error text stay
outside the session log.

## PODxt normal editor action inventory

PODxt UI command records use `control: "podxt_command"` and a closed `podxt_action` identifier. The Live sidebar recall retains its `podxt_channel` identifier and separate channel evidence. Button records describe invocation, including picker admission and cancellation where applicable. Applied and failed records describe the observed outcome. File and Locker open carry the action through parsing and a subsequent unsaved-edits prompt. Exports and local backup verification carry the picker operation through the local result. Widget labels, filenames, tone names, metadata and confirmation text remain outside the log.

| Surface | Covered commands |
| --- | --- |
| File actions | Open menu, show file editor, open a tone file in the PODxt tab, import library backup, create tone/bundle/collection, both Practice samples, export file tone list, save copy, request/confirm/cancel revert, Undo and Redo |
| File stage and document prompts | Save copy and open, discard and open, cancel open, apply name and metadata, open a playing tone as a file copy, return to playing tone, browse or explicitly open a sidebar channel copy, select file bank/tone, open Manage entry, duplicate/remove/move entry, select stage block, reset EQ, open Model packs, tap tempo |
| PODxt close prompts | Keep editing, discard staged Locker changes or tone edits, discard retained drafts, save/discard tone or bank, apply/discard pending AMP choice or EQ reset |
| Live stage | Edit, Live, Read playing tone, view staged tone, apply/discard staged edits, request/cancel live Undo, recall and confirm/cancel channel switch, review/close Store, verify Store backup, confirm/cancel Store, open/stop/dismiss tuner |
| Automatic and diagnostic operations | Startup tone, automatic tone-bank refresh, physical and passive Follow, session draft replay, edit-lock retry, diagnostic tone/packs/globals reads, read cancellation, recover/end edit session, verify whole-tone backup and resend |
| Tone Locker files and backups | Open/close Locker, choose folder, select/open/copy file tone, save clipboard, select backup slot, open backup copy, drop a device tone to save a new file |
| Tone Locker device and Sync | Read/cancel library, save backup, stage bundle, export list, select device slot, open/copy device tone, stage clipboard or editor tone, review/dismiss channel preview, stage rename, queue all or selected slots, revert selected or all, stage a dropped tone, choose backup, prepare/confirm slot, cancel Sync or pending Store |
| Original Store | Select destination bank and slot, verify original backup, confirm Store, cancel before dispatch |

Live value events keep `control: "podxt_control"` and carry a `podxt_control` object with the logical `id`, the main MIDI controller number `cc` and `low_cc` for split values. The IDs come from the typed PODxt control inventory. The action records encoded old/new dial or choice values, or logical on/off for switches, including the inverted amp enable. For example, Drive is `drive` on CC 13 and Tempo uses CC 89/90. The fields describe control values and do not include message bytes.

Staged and file value events use the same control IDs where the editor and Live share a control. The action kind is `podxt_edit`. It identifies the file or staged scope and records the switch, dial, choice or Tap gesture. The acted-on widget or its commit path supplies pointer or keyboard input. Ambiguous provenance is recorded as `other`. Staged values use controller encodings, including the full split value. Their batch operation carries queue and coalescing records through Apply and checked readback or Discard. A Tap that commits a tempo shares the value operation. File edits report the local apply or failure and use the known host value, including full float32 precision, logical switches and catalog model IDs. An absent or unrecognized prior file value is recorded as null. File and staged dial drags submit on release. Opening or canceling a field or selector, a repaint and a same-value edit produce no value event.

The separate `podxt_file_control` IDs cover file-only linked Variax controls, other known file parameters without a matching Live ID, and local Load amp defaults and model pack preview switches. These records contain typed numeric or switch values. Bulk EQ reset, Undo and Redo retain their command records. The value records describe the selected control and omit automatically updated companion fields.

The existing worker keeps one operation through tuner enable, global queries, disable, and dismissal. Library workers keep the operation through identity, addressed reads, checked release or retained-receiver publication, and completion. Automatic tone-bank refresh uses the shell startup attempt operation supplied to the editor. Store records its existing identity and saved-slot preflight, two dispatch frames, typed acknowledgement outcome, and verification readback. Follow carries a physical notice through the queued read and replay. Owned sends and retains use the existing scopes and release behavior. The device hooks record matched replies, known incomplete and rejected replies, timeouts and scheduled retries where the family makes those decisions, with the request and reply kinds, route class and sequence. PODxt addressed reads retain every send, received packet and logical result. Routine empty polls and successful continuity samples are omitted during addressed reads so concurrent operations have room to log their results. Logging adds no device requests.

Presentation-only expanders and disabled widgets follow the shared UI coverage ledger. Device Check and Rig Check have separate action inventories. The #310 paired startup regression and packaged desktop and owner-rig acceptance remain tracked on #320.

The Variax step 3 fixture exercises the existing identity retry and expected-reply logic with a scripted link. PODxt headless editor tests exercise the actual sidebar, confirmation controls, Drive knob and amp switch through scripted transactions. Normal toolbar tests exercise Edit, file copy, picker cancellation, return to the playing tone, one checked read and a separate offline disk save. They verify no device requests for the local actions, the exact fake read exchange, shared operation IDs, filename and tone-name omission, and no repaint events. File and staged headless tests cover pointer and keyboard value commits, mixed-input and ambiguous provenance, cancelled controls, file Undo, staged discard and zero device traffic for local edits. Scripted checks assert retained-route and cached-slot evidence, the 128-tone bank followed by two exact six-request recalls, physical Follow supersession, draft replay, a Store acknowledgement and subsequent readback, and a normal tuner button followed by the exact enable, query and disable traffic.

Headless shell frames exercise the Home Open file button, shortcut admission and blocking, in-editor Open and Save As cancellation, Help → Diagnostics export cancellation, manual detection refusal, startup download Skip, opening a completed device editor, and hiding, restoring, and manually closing sync progress. They also exercise the disabled Close button while busy and timed dismissal after completion. They verify operation IDs, bounded JSON records, route and file privacy, and silence on repaints. The scripted sources verify that the same identity and download counts hold and that detection refusal adds no scan. Native picker and file-manager acceptance remains pending.

### Lane 4 PODxt coverage audit (#333)

The audit covers the production stage, Tone Locker and PODxt diagnostics in
`src/families/podxt/` and protocol entry points in
`crates/line6-devices/src/family/podxt/`. It follows clickable and editable
responses, dials, drag and drop, shortcut and focus handlers, popup decisions
and picker callbacks through their normal callers. The older compatibility
widgets are reachable only in tests (`legacy_control_widgets`). Disabled
controls and presentation-only expanders and pick lists are excluded. Text
fields stage private names, metadata and consent phrases locally. The table
maps their submission decisions. Tests described as behavioral exercise the
route without asserting its JSON records.

| Widget or decision | Record | Offline evidence |
| --- | --- | --- |
| File actions menu, Open file editor, and Back to playing tone | `file_actions`, `open_file_editor`, `back_to_playing_tone`, accepted | `normal_editor_buttons_log_picker_cancellation_and_one_checked_read`, `connected_file_and_device_library_previews_keep_the_playing_snapshot_until_disconnect` (navigation behavior) |
| Open button and shell Open shortcut into PODxt, import backup folder, New Tone, New Bundle, New Collection, both Practice choices | `open_tone_file`, `import_library_backup`, `new_tone`, `new_bundle`, `new_collection`, `practice_amp_and_effects`, `practice_stompbox_collection`. The picker records queued or blocked, then accepted or cancelled. Parse or construction records applied, failed or a queued unsaved-edits prompt. | `shell_open_keeps_a_dirty_podxt_document_when_the_prompt_is_cancelled`, `offline_startup_imports_full_backup_and_browses_only_channels_in_stage` (import behavior). Individual New and Practice records lack normal-frame assertions. |
| Save copy from File actions or shell Save As, export file tone list, Revert / Confirm / Cancel, Undo / Redo from stage or shell keyboard | `save_copy`, `export_file_tone_list`, `revert_file_edits`, `confirm_file_revert`, `cancel_file_revert`, `undo_file_edit`, `redo_file_edit`. Picker and local save/export outcomes are correlated. Shell logs shortcut origin before dispatch. | `normal_editor_save_copy_logs_the_outcome_without_file_or_tone_names`, `file_widgets_log_committed_values_and_skip_cancelled_edits`, `undo_and_redo_follow_the_selected_bank_position` (history behavior). Revert confirmation and export lack dedicated JSON assertions. |
| Open another PODxt document, Save copy and open, Discard and open, Cancel | `save_copy_and_open` logs its picker and local save, then applies the original pending document on that document operation. `discard_and_open` and `cancel_open` carry the pending open operation when supplied. | `shell_open_keeps_a_dirty_podxt_document_when_the_prompt_is_cancelled`, `offline_channel_copy_correlates_cancel_and_discard_without_device_requests`. Save-and-open completion lacks a dedicated JSON assertion. |
| Close decision tree for modified Locker, staged tone, retained drafts, dirty file or bank and outstanding AMP/EQ work | `keep_editing_on_close`, `discard_locker_changes_on_close`, `discard_staged_edits_on_close`, `discard_drafts_on_close`, `save_tone_and_close`, `discard_tone_on_close`, `save_bank_and_close`, `discard_bank_on_close`, `apply_pending_amp_on_close`, `discard_pending_amp_on_close`, `apply_pending_eq_reset_on_close`, `discard_pending_eq_reset_on_close`. Save routes retain file results. | `retained_draft_status_survives_file_preview_and_warns_before_close`, `pod_amp_stage_only_quit_resolves_failed_apply_and_other_quit_prompts`, `podxt_eq_reset_stages_applies_discards_and_resolves_quit_before_dirty_prompt` (behavior). Close decision tree lacks per-branch JSON assertions. |
| Tone name Apply or Enter on focused field, metadata Apply | `apply_name`, `apply_metadata` with accepted and typed result. Draft text is excluded. | `file_strip_edits_and_metadata_stay_with_selected_tone_and_undo` (behavior). Pointer versus Enter is not encoded for the command. |
| File bank and tone rows, Manage entry, Duplicate, Remove, Move up and Move down | `select_file_bank`, `select_file_tone`, `manage_entry`, `duplicate_entry`, `remove_entry`, `move_entry_up`, `move_entry_down`, accepted. Local selection IDs and mutation results are not recorded. | `file_strip_edits_and_metadata_stay_with_selected_tone_and_undo`, `undo_and_redo_follow_the_selected_bank_position` (selection behavior); no per-command JSON assertion. |
| Channel sidebar in Live, Edit/historical/backup row activation, context menu Open as file copy, Edit a file copy | Live uses `podxt_channel` and typed channel evidence. File paths use `view_channel_copy`, `open_channel_copy`, `edit_playing_copy` with accepted or blocked, then decode or pending document outcome. Opening the context menu itself is presentation only. | `connected_sidebar_distinguishes_cached_and_opaque_comparisons_and_cancel_sends_zero`, `offline_channel_copy_correlates_cancel_and_discard_without_device_requests`, `normal_editor_buttons_log_picker_cancellation_and_one_checked_read`. Context-menu selection shares the wired open path but lacks its own JSON test. |
| Signal-chain block selection, bypass/toggle, pre/post drag or accessible placement, EQ reset | `select_stage_block`, `reset_eq` with result. Enable and route changes use typed switch and choice values. Block selection omits the selected block. | `routing_edit_moves_the_file_slot_and_can_be_undone` (behavior), `normal_live_drive_drag_and_amp_switch_log_one_coalesced_checked_batch`, `file_widgets_log_committed_values_and_skip_cancelled_edits`. |
| Stage model/Cab/Mic and every rendered stage selector or dial, compact Tempo/Pedal/Tweak/linked family/model, Tap, file Load amp defaults and pack switches | `podxt_control` or `podxt_file_control` with typed old/new values and disposition. File and staged commits include acting-widget provenance. Live reports encoded changes and batch queue/coalescing without input provenance. Identical edits, opening or cancelling an editor and repaint emit no value change. `tap_tempo` also covers the first tap. `open_model_packs` covers the menu. | `mixed_input_widget_provenance_uses_the_acting_widget`, `file_widgets_log_committed_values_and_skip_cancelled_edits`, `staged_widgets_log_each_queued_value_without_device_io`, `normal_live_drive_drag_and_amp_switch_log_one_coalesced_checked_batch`, `tap_does_not_reuse_a_different_tone_or_document_interval` (behavior). |
| Tone Locker open, explicit Close, Escape, embedded window X and native viewport close | `open_tone_locker`, `close_tone_locker`; the four close routes converge on one accepted record. | `tone_locker_opens_by_keyboard_and_keeps_file_and_editor_state_across_close_routes` (headless behavior and viewport handling); native window acceptance pending. |
| Locker Choose folder, select/open/copy file tone, save clipboard, select/open backup slot, drop device tone into file list | `choose_file_folder`, `select_locker_file`, `open_locker_file`, `copy_locker_file_tone`, `save_locker_clipboard`, `select_backup_slot`, `open_backup_copy`, `save_dropped_device_copy`. Picker, load, copy and drop-save results use the initiating operation. Drag start and rejected or abandoned drops have no distinct record. | `tone_locker_browses_imported_amp_and_fx_setups_offline`, `tone_locker_opens_by_keyboard_and_keeps_file_and_editor_state_across_close_routes` (behavior). Normal-frame picker/drop JSON assertions remain a gap. |
| Locker Read/Cancel library, Save backup, Stage bundle, Export device list, select/open/copy device tone, stage clipboard or editor tone, drop file onto slot, stage rename, review/close channel preview | `read_library`, `cancel_library_read`, `save_device_backup`, `stage_device_bundle`, `export_device_list`, `select_device_slot`, `open_device_copy`, `copy_device_tone`, `stage_clipboard_tone`, `stage_editor_tone`, `stage_dropped_locker_tone`, `stage_slot_rename`, `review_locker_channel`, `dismiss_locker_channel_review`. Typed picker and action outcomes where applicable. Review is local. | `tone_locker_keeps_staged_destination_without_device_requests`, `send_bundle_stages_only_changes_and_preserves_unassigned_device_bytes`, `channel_review_warns_only_for_a_different_linked_model` (behavior); `library_retries_only_the_missing_address_and_continues_after_the_guard` (exchange). |
| Locker Sync all or selected, revert selected or all, choose backup, prepare next slot, cancel Sync | `queue_sync`, `queue_selected_slot`, `revert_selected_slot`, `revert_staged_slots`, `choose_sync_backup`, `prepare_sync_slot`, `cancel_sync`, then `store_sync_slot` for each confirmed dispatch. The queue and per-slot Store use separate operation IDs. | `slot_type_is_checked_and_failed_sync_keeps_edits_staged`, `store_holds_the_rig_lock_and_cancellation_ends_before_the_first_write` (behavior and worker records). Full UI queue-to-Store correlation and JSON coverage remain open. |
| Edit, Live, Read playing tone, Show staged tone, Apply/Discard staged, request/cancel live Undo, channel confirm, Cancel switch or Escape, Cancel cached selection | `enter_edit`, `enter_live`, `read_playing_tone`, `view_staged_tone`, `apply_staged_edits`, `discard_staged_edits`, `undo_live_edits`, `cancel_live_undo`, `confirm_channel_switch`, `cancel_channel_switch`. Batch and recall choices retain their operation. | `playing_tone_read_uses_one_command_for_pointer_recovery_and_keyboard_read`, `normal_editor_buttons_log_picker_cancellation_and_one_checked_read`, `connected_sidebar_distinguishes_cached_and_opaque_comparisons_and_cancel_sends_zero`, `staged_widgets_log_each_queued_value_without_device_io`. |
| Tuner button, Stop or Escape, dismiss or Escape after cleanup, advanced Stop | `open_tuner`, `stop_tuner`, `dismiss_tuner`, correlated with the active tuner worker. Resize and persisted window geometry are presentation. | `normal_tuner_button_correlates_scripted_queries_off_and_dismissal`, `tuner_pairs_use_receipt_time_and_escape_waits_for_worker_release`, `tuner_close_requests_stop_and_cleanup_error_survives_attachment_loss`. |
| Diagnostics tone/packs/globals/library reads, read cancellation, Recover/End edit session, Verify backup and whole-tone resend | `read_diagnostic_tone`, `read_diagnostic_packs`, `read_diagnostic_globals`, `read_library`, `cancel_diagnostic_read`, `cancel_library_read`, `recover_edit_session`, `end_edit_session`, `verify_whole_tone_backup`, `resend_whole_tone`. Show control values and diagnostics disclosures are presentation. | `diagnostics_recovers_after_a_timeout_and_discards_a_late_dump_before_resending`, `abandoned_or_ambiguous_diagnostics_reads_block_later_workbench_reads`, `whole_tone_send_is_byte_identical_to_the_original_encoder`. Picker and command records lack independent normal-frame tests for some diagnostic actions. |
| Current Store open/close, backup verification, original bank/slot picker, original/current/Sync confirmed Store and cancel before dispatch | `review_current_store`, `close_current_store`, `verify_current_store_backup`, `verify_original_store_backup`, `select_store_bank`, `select_store_slot`, `store_original_slot`, `store_current_tone`, `store_sync_slot`, `cancel_store`. The confirmation text stays local. Destination selection records omit old/new slot values. | `store_holds_the_rig_lock_and_cancellation_ends_before_the_first_write`, `typed_confirmation_and_closed_policy_stop_before_store`, `cancellation_immediately_before_dispatch_prevents_both_write_frames`. Original destination and picker decisions lack dedicated normal-frame JSON assertions. |

Family functions receive an already gated `Session`. Application entry points
install `observe_device` on the executing worker or ordered receiver. The
transport adapter that owns the link reports checked release where it does one.
The table marks caller-owned routes separately. Request/response records are
classified labels and optional sequence, route and elapsed time. A successful
send is not a successful readback. Only procedures that already retry do so
with an observer installed.

| Device entry point | Scope and observed outcomes | Offline evidence |
| --- | --- | --- |
| Current/Library/ToneBank/Packs/Globals/Follow diagnostics, startup tone and auto bank refresh (`platform_read`, ordered bank dispatch, `read_live*`, `read_verified_current_tone`, `read_stored_tone*`, `read_packs`, `read_global`, `read_status`) | Read command, or the shell's startup operation, scopes the owned or ordered worker. Typed identity, global/packs/playing/stored requests and replies, incomplete/orphan/timeout, retry and cancellation outcomes. Ordered work records retained coverage or checked release. Owned macOS records checked release. Owned Linux fallback has the release gap below. | `diagnostics_recovers_after_a_timeout_and_discards_a_late_dump_before_resending`, `library_stops_after_three_missing_dumps_at_one_address`, `linux_sidebar_uses_one_receiver_from_startup_bank_through_clean_round_trip`, `connection_sync_adopts_only_a_complete_released_result`. |
| Physical Follow, passive Follow, `follow_window`, `follow_action`, `listen_channel_recall` | Linux attachment notice to read and replay; macOS passive lease under `follow_playing_tone`, with queued reschedule on yield, qualified replies, latest notice, cancellation/discard and checked release. Family passive listen is caller-scoped. | `connected_sidebar_follows_latest_physical_notice_across_recall_release`, `mac_follow_settles_the_latest_program_and_publishes_after_release`, `passive_window_expires_without_sending_if_the_expected_channel_never_settles`, `cancellation_before_or_during_settle_sends_nothing`. |
| Live Get, Recall and return, cached recall, draft replay, Controls/Send and Undo (`get_editor_buffer*`, `recall_editor_channel`, `recall_live_channel*`, `try_cached_recall`, `restore_channel`, `playing_channel`, `edit_editor_buffer`, `send_whole_tone`) | Ordered dispatch or `platform_edit` uses recall/control/command scope. Records identify source comparison and consent outcomes, lock retry, requests/replies, partial or stale evidence, cancellation and checked release where performed. Native checked Recall, Follow, replay, Controls and Undo use scoped Linux MIDI or checked macOS USB. Some Get and whole-tone sends use the owned fallback. Standalone return is scoped by its rig/probe caller. | `connected_sidebar_recall_2a_2b_2a_publishes_only_after_checked_release`, `sidebar_recall_rejects_a_shared_receiver_with_uncertain_close`, `normal_live_drive_drag_and_amp_switch_log_one_coalesced_checked_batch`, `live_edits_match_encoder_order_and_amp_defaults_stay_off`, `dump_echo_cannot_pass_as_readback_and_cancelled_send_terminates_sysex`. |
| Tuner (`ReadCommand::Tuner`, `tuner_window`, family `tuner`) | Panel uses read scope. The family emits enable, note/deviation global replies or deadlines and disable cleanup, followed by adapter release. A cancelled tuner still disables once enabled; release failure remains visible. Standalone family tuner inherits the caller scope. | `normal_tuner_button_correlates_scripted_queries_off_and_dismissal`, `tuner_close_requests_stop_and_cleanup_error_survives_attachment_loss`. |
| Original/current/Sync Store (`platform_store`, `store_tone*`) | Worker scopes identity, addressed preflight, two write frames, ACK success/refusal/timeout, addressed verify and release. Cancellation competes with the dispatch boundary. After dispatch the existing transaction never retries the write. Owned Linux release is a gap. | `store_holds_the_rig_lock_and_cancellation_ends_before_the_first_write`, `first_transport_error_is_indeterminate_and_is_never_retried`, `negative_reply_silence_and_readback_mismatch_report_slot_state_unknown`. |
| Library snapshot and proof (`read_library`, `capture_library`, Linux `LinuxSnapshotAttachment`, macOS `capture_macos_usb_library`) | Caller owns the operation. Native adapters check finalization. Fresh capture now forwards route class, records identity/current/299 addressed locations/current return through the existing family observer and carries cancellation on the Linux wrapper. No normal Workbench caller of the proof adapter was found. Device Check uses its own scoped library worker. | `complete_capture_finalizes_its_link_under_lock_and_binds_one_manifest` asserts route on sends and replies and the same exact 302 writes; `explicit_import_preserves_all_banks_while_snapshot_proof_requires_playing_tone_and_cleanup` covers rejected release. |
| Other family callers (`identify_podxt_live`, `discover_unique_identity`, `read_current`, `find_channel`, `switch_channel*`, `listen`, `stomp_test`, `live_edit_test`, `live_settings_test`, `apply_live_settings`, `release_variax_control`, `set_linked_variax_model`) | Family Session emits typed traffic when scoped. Shared detection owns discovery/retained receiver. Rig Check owns step context and port release. Probe or CLI callers use their own capture/log and transport; a family function alone cannot establish a Workbench session operation or checked release. | Detection and Rig Check scope belong to #324/#331. The offline crate and probe suites exercise requests and refusals; they do not establish shared JSONL coverage for standalone probe invocations. |
| Standalone #242 recall evidence (`recall_diagnostic::observe`, `podxt-recall-evidence`) | Caller holds the verified PODxt link. The family sends identity and before/after Channel and Edited queries inside fixed windows. A failed window stops the sequence without retry. Typed window outcomes and raw reply evidence go to the probe callback. This is an owner probe with its own local output, outside the Workbench JSONL operation. | `exact_order_and_full_clocked_windows_with_split_replies`, `missing_wrong_id_echo_malformed_and_duplicate_globals_stop_before_next_request`, `wrong_route_or_closed_gate_stops_before_any_poll_or_send`. |
| Separate firmware evidence `firmware_read::read` | Closed before identity by `APPROVED_FIRMWARE_READ`. Scripted internal flow validates read-only identity/current/all slots/closing. There is no normal Workbench caller; a future caller owns scope and release. Raw evidence callback stays outside the session log. | `closed_approval_refuses_before_identity`, `both_versions_read_the_current_tone_and_every_slot_without_selecting`, `malformed_or_silent_tone_stops_the_sweep_after_one_request`. |

Privacy review followed arguments from producers through the session JSON
serializer. Commands carry closed IDs/dispositions and control changes use
catalog/controller/host encodings. Transport records serialize named request
and reply kinds, route class, sequence and duration. The recall path records
bounded channel and controller differences and an evidence category for name
mismatch and opaque fields. It does not send names, arbitrary errors, backup
or picker paths, endpoint serials, or raw reply/preset bytes to the JSON sink.
The raw file, firmware and probe data APIs are outside that sink. The
normal-frame copy cases assert private names are absent and issue zero
device requests.

Remaining under #320/#333, with owners:

- Lane 4 and Lane 1 (shared transport, #324) own checked release for the
  normal editor's owned Linux `RawMidiLink` fallback (read, Store and
  applicable Get/Send). It currently relies on descriptor drop. A scoped
  release change needs one failure-propagation decision across these callers
  and scripted release coverage. The ordered receiver and checked edit routes
  already have release evidence. This audit leaves native routes unchanged.
- Lane 4 and Lane 6 (shared schema) own richer selection identity, typed
  old/new values for bounded selections, native/keyboard command provenance,
  outcomes for command-only mutations, and end-to-end Locker Sync correlation.
  Individual JSON test gaps are marked in the UI table. Rejected/abandoned
  drag-and-drop and discarded private text drafts have no independent
  disposition. Covering those requires deciding which UI editing gestures
  count as attempts without capturing draft content or filesystem identifiers.
- Lane 2 (#331) owns the Rig Check PODxt operations and step context. Lane 5
  owns standalone probe paths in the #333 audit. The Gatekeeper and owner
  own packaged/native picker, port and hardware acceptance (#320).

### Variax family transaction inventory

The Variax family emits closed protocol observations through the device session observer. The observation includes the operation, outcome, optional reply category and reason, and the request attempt for identity, metadata and buffer reads. A preset position, when known, is zero-based in bank-major order (0–59). Sweep totals are bounded to 60 presets and 12 bank names. Variax records omit device identifiers, control values, names, raw reply data and display errors.

| Procedure | Observed protocol decisions |
| --- | --- |
| Identity and preflight | Expected identity, silence, orphan tail, incomplete reply, unrelated traffic, existing resend decision, and supported-identity check. Save preflight includes the separately authorized post-release inquiry when the caller runs it. |
| Settings and library | Metadata block replies, buffer and bank-name outcomes, selected and read preset positions, sweep completion or partial totals, unique/absent/ambiguous original match, and return read-back result. |
| Follow and listen | Identity admission, session setup, classified input and discarded replies. Follow program changes carry a preset position. Knob and tuning-override events carry their categories only. |
| Writes and other reads | Full upload, difference and store acknowledgement, store and edit read-back, bank rename, slot and firmware-evidence reads, and string-level RAM read, edit verification and store request. |
| Cleanup | Session-off, bridge-off and DSP restoration send outcomes. Native descriptor release is recorded by the transport or worker that owns it. |

The scripted startup failure runs the production refresh procedure with an orphan tail followed by an incomplete second identity and verifies that the sweep never starts. A separate scripted partial sweep verifies bank-read timeout, unique match, verified return and failed bridge release in order. Both compare the entire outgoing sequence and simulated elapsed time with the observer disabled. Editor worker correlation, same-session reuse and full app acceptance are tracked in #320, #324 and #327.

### Rig Check session log

Opening the Rig Check wizard or a text-mode run starts a local session log.
The path is `rig-check/logs/workbench-session-<20-digit Unix milliseconds>-<unique suffix>.jsonl`
under the Workbench platform data root listed above. Rig Check honors the
absolute `VARIAX_WORKBENCH_DATA_DIR` override. Report output selection through
`--out` continues to select the report directory. The log uses the shared
profile, size, retention and drop-reporting rules. Catalogue printing, audio
comparison and mockup generation exit without starting a session log.

`rig_check` records identify practice or real mode, runner phase and catalogue
step where applicable. A catalogue attempt has one operation ID. Checked port
boundaries and observed PODxt and Variax exchanges point to it using
`parent_operation`. The port records logical direct USB, relayed USB, raw
MIDI or simulated routes. Native transport
records can carry a more specific route. INFO and higher levels preserve
stage admission and results, claim and checked release, retries, cancellation,
and Variax preflight, sweep and preset return under TRACE queue pressure.
TRACE records describe consent,
Run, Skip, Stop, retry and guided controls, listening answers, typed save
decisions, result choices and Back. Logs omit entered text, identifiers,
paths, raw transport data, and report-only comparisons and evidence.

| Entry points | Recorded coverage |
| --- | --- |
| Runner, port and device session wrappers | Admission, refused or skipped stage outcomes, cancellation, claimed or reused link, and checked open/release. |
| PODxt identity and reads | Identity and current tone, playing-channel query, Channel 1A, editor Get and the 299-entry sweep across tones, amp setups and FX setups. Steps use their existing attempt budgets. Retry facts carry the next attempt and the timeout, incomplete reply or orphan-tail reason. The separate one-bank step was retired in #277. |
| PODxt store and checked release | Backup and slot preflight, confirmation choice, store and commit sends, acknowledgement or timeout, slot read-back and final verification. On direct USB, checked PODxt release is correlated to the stage that caused the interface change or cleanup. |
| Variax identity, program, settings and library reads | Existing identity and startup checks, current and selected reads, family sweep, original-preset return and verification. |
| Guided selector, knobs and VDI recovery | Follow categories, whether the expected change was seen, and disconnect and re-verification outcomes. |
| Variax audition, live edit, save and Sync | Family upload and readback, save preflight and reopen, typed confirmation result, acknowledgement or silent timeout, restore and Sync. |
| Firmware evidence, continuation, pending recovery and rig guard | Stage results, read-only revalidation and recovery, final checks and release. |

PODxt transport events carry typed request and reply classes. The optional
stored-read end marker has its own received class, including when a packet
also finishes a dump. The library sweep keeps logical sends and replies and
omits routine packet fragments to preserve space for later stages. Its bank
boundaries, retry decisions, verification and checked release are retained
at INFO or higher.

Fake relayed and direct USB runs compare the outgoing sequence, each transport write and
its simulated timestamp, total elapsed time, confirmation cards and rendered
report with logging enabled and disabled. The report comparison fixes its wall-clock fields. The scripted
failures exercise identity retry, timeout, cancellation and checked release,
including release failure with the WARN filter. A scripted run holds the
writer while TRACE saturates the queue, then verifies correlated milestones
and per-severity drop counts. PODxt fixtures exercise current-tone retry,
both packet shapes of the optional end marker, rejected replies, cancellation,
the bank sweep, verified and silent stores, and checked release success and
failure. Packaged acceptance and owner-run hardware verification are pending.

### Lane 5 audit (#333)

Reviewed Rig Check, the Variax device-family entry points, and the tracked
`tools/` device commands from `bd36664371d6c21b653f4ee3ea270c2497ca92c4`.
PODxt catalogue procedures belong to Lane 2 under #331. The shared Rig Check
runner, mixed-family recovery and guard, and the standalone tools are listed
here where they cross that boundary.

#### Wizard and terminal decisions

Runner answers use the typed `rig_check` `decision` event at TRACE with prompt
and choice. Its phase, step and operation identify where the answer was
handled. Local controls use TRACE `control` with fixed control and disposition
values. They carry only a mode, preview visibility or catalogue ID when
applicable. Selector and file-copy admission and completion share a child
operation for that invocation. Local window activity has its own operation
across attempts in the same window. The navigation choice identifies the
target catalogue result when one is selected in the sidebar.

| Surface and routes | Record or gap | Offline evidence |
| --- | --- | --- |
| Start new, Practice, Real rig / This Mac / This computer | `start_new` accepted with launch mode when supplied, or `mode` accepted for the explicit choice. Runner `run_started` records the resulting mode. | `startup_opens_saved_reports_without_starting_a_run`, `the_channel_operator_runs_practice_mode_from_another_thread`, scripted runner parity. Startup mode records need a dedicated assertion. |
| Open last report, Choose report, Browse Application Support | `open_last_report`, `choose_report`, `browse_legacy_reports`. Accepted on invocation, applied for a valid resume plan, failed for an incompatible or unreadable report, cancelled for a dismissed picker. | `report_picker_frames_record_cancel_and_parse_failure_without_private_paths`, `startup_opens_saved_reports_without_starting_a_run`, resume parser tests. Native picker checks and direct success assertions on both open buttons remain pending. |
| Launch Preview report / Hide report, Resume | `preview_report` records visibility and applied or failed. `resume_report` accepted with target and mode. Runner records revalidation, resume admission and results. | `startup_opens_saved_reports_without_starting_a_run`, `collected_legacy_report_with_stopped_guard_runs_only_guided_checks_and_a_fresh_guard`, `ordinary_resume_offers_a_failed_or_interrupted_live_step_without_auto_restore`. Resume record from a valid launch frame needs a dedicated assertion. |
| Startup, evidence, or recovery notice, Quit or Accept and continue | `start`, `evidence` or `resume` with accept or decline. Quit has default focus. Terminal accepts A/Accept; other input declines. | `the_start_notice_defaults_to_quit_and_save_needs_the_exact_text`, `declining_notice_or_skipping_card_leaves_no_evidence_traffic`, recovery tests and full runner parity. |
| Run/Start, Skip, Stop the run and equivalent R/S/Q shortcuts; default Enter skips. Terminal also accepts the printed words. | `stage` with run, skip or stop. The runner logs admission, refusal, completion and cancellation as applicable. | `keyboard_shortcuts_run_and_stop`, `the_step_card_shows_its_sections_and_enter_skips`, `nothing_runs_without_an_explicit_run`. |
| Typed save confirmation, Save or Skip; terminal exact phrase or blank | `save` with accept, mismatch or decline for values returned to the save procedure. The GUI disables Save for a mismatched phrase. | `the_start_notice_defaults_to_quit_and_save_needs_the_exact_text`, `a_wrong_or_missing_confirmation_saves_nothing`, `full_run_with_listening_and_saves_has_the_same_report_and_device_actions`. |
| Guided OK/Skip/Stop; Continue during watch, running Stop and +10 seconds; terminal guided controls | `guided_ready` run/skip/stop, `guided_advance` continue/extend, `stop` stop; runner cancellation is a separate event. | `running_shows_latest_action_count_time_and_playing_notice`, `repeated_work_reports_completed_counts_and_guided_waits_have_a_limit`, `stop_during_countdown_listen_or_identity_read_never_starts_another_check`. Direct frame assertions for Continue/Extend records remain pending. |
| No Variax / Try again, and guided action not seen Try again / Skip / Stop | `cable_connected` decline/accept; `guided_retry` repeat/skip/stop, with subsequent family retry and stage outcome where applicable. Terminal uses the printed responses. | `retrying_after_a_cable_check_can_find_the_guitar`, `notices_complete_listening_and_the_return_is_checked_once`, `identity_retry_cancel_and_release_preserve_the_transcript_clock_and_report`. |
| Listening Yes, No or Not sure; terminal aliases and optional note | `listen` with yes/no/not_sure. Note stays in the report path. | `full_run_with_listening_and_saves_has_the_same_report_and_device_actions`. |
| Result Continue/Stop/Repeat this step, or Try again after a retryable save preflight; terminal C/Q/R and aliases | `result` with continue, stop or repeat. New catalogue attempt and operation on repeat. | `try_again_is_shown_only_for_an_active_save_result_before_upload`, `stop_at_a_result_offers_the_guard_without_offering_another_step`, `repeating_a_listening_step_sends_and_returns_again_without_repeating_saves`. |
| Different opens evidence entry; Record difference click or Enter; Cancel. Terminal D/Different, exact text, or blank/EOF. | `report_difference` accepted or cancelled on the editor route, and `result/different` on submission. Only the private report receives the typed text. | `different_opens_a_field_and_enter_records_exact_text`, `different_accepts_exact_display_text_after_d`, full scripted parity with private-answer omission. Direct assertions for GUI open/cancel records remain pending. |
| Back button or Backspace, terminal B/Back; choose a previous or current sidebar result; Return to current step or C, terminal C/Continue/Return or Enter | `history/back` on the current attempt, `review_result` applied with selected catalogue ID, `return_to_current_step` applied. Tab navigation and focused Enter/Space act through the same buttons. | `backspace_reviews_previous_results_and_c_resumes_the_same_card`, `clicking_a_finished_step_replays_it_without_continuing_the_active_result`, `terminal_back_replays_history_without_sending_messages_and_resumes_the_same_prompt`. |
| Blocked resume Open source report or Start fresh after verified release; open/hide attempt report when release could not be verified | `open_source_report` accepted plus applied/failed; `start_fresh` accepted; `preview_report` applied with visibility. | `blocked_resume_offers_safe_report_focus_and_a_fresh_start_without_a_plan`, `failed_release_opens_only_the_attempt_report_and_never_restarts`. These assert routing and safe focus. |
| Summary Preview results / Hide results and Save report; terminal copy uses path or Enter to skip | `preview_report` with visibility; `save_report` accepted, then applied, failed or cancelled under the same operation. Save keeps the original on a destination collision. | `report_save_records_outcome_and_preserves_the_first_copy`, `report_copy_records_cancel_and_success_without_path_or_contents`. |
| Window close or terminal EOF during a pending prompt | Existing safe fallback and available runner decision/outcome. Gap for distinguishing an implicit close/EOF from an explicit answer and for a close before the runner starts. | `the_channel_operator_runs_practice_mode_from_another_thread`, terminal EOF paths. #333 Lane 5 with shell close ownership review. |

Show/Hide technical details, scrolling, focus, hover and other display-only
expansion produce no events. The confirmation and evidence text edits are
private drafting fields. Their submitted decision or cancellation is recorded
with no typed text, counts, key text or clipboard contents. Repaints and
disabled widgets do not invoke these actions. Command-line mode selection is
reflected in `run_started`. The report output directory, local engine folder
and evidence destination stay outside the session log. Catalogue, mockup and
offline audio comparisons do not start a device run.

#### Device operation entry points

Family APIs receive a caller-owned `Session`; its closed protocol
observations flow into the caller's operation and don't allocate a second
app-level scope. Rig Check installs `observe_device` on the same thread in
`diagnostics::device`, including the child scopes for the Variax session,
claim and checked release. Type and route come from the closed enums. Native
release belongs to the link owner, and the family records protocol cleanup
such as Session Off, Bridge Off and DSP restore. The tests below identify
whether the evidence is a diagnostic assertion or a protocol fixture.

| Entry points | Record, scope or gap | Offline evidence |
| --- | --- | --- |
| Rig Check 0.2 direct inventory, 0.2/1.1 OS USB inventory and 8.1 audio inventory | Direct inventory has a route-bearing `boundary/inventory` child and correlated catalogue result. OS inventory uses the catalogue operation and result. These are passive inventories with no send, wait, claim or release. 8.2–8.5 have no stream implementation. | `direct_usb_inventory_records_route_without_claiming_or_sending`, `computer_report_preserves_passive_usb_evidence_and_inventory_errors`, `real_mode_never_offers_audio_cards`. |
| Rig Check 1.2 `open_and_release`; `claim_variax`, `checked_variax_release`, `checked_direct_release`, port cleanup | Typed claim/reuse and release boundaries, route and outcome. Descriptor release is checked on the existing exits. | `the_report_records_port_speed_and_drivers`, `warn_profile_keeps_failed_checked_release_and_filters_ui_choices`, `final_cleanup_failure_fails_the_guard_and_releases_the_handle`. |
| Rig Check 3.1–3.5 identity, settings, full buffer, sweep and single selected preset | `with_variax` / `with_variax_progress` observe identity attempt, reply, retry, timeout, selection, settings spans, library sweep and verified return. Runner observes cancellation and final outcome. | `identity_retry_cancel_and_release_preserve_the_transcript_clock_and_report`, `direct_usb_silence_records_timeout_and_preserves_the_run`, `variax_reads_compare_with_the_backup_and_return`. |
| Rig Check 3.7 firmware evidence | Same Variax child scope for identity, settings, firmware program spans and checked cleanup. Practice uses recorded replay. Report evidence may contain bytes. Session log carries category and bounded stage outcomes. | `declining_notice_or_skipping_card_leaves_no_evidence_traffic`, `stop_during_evidence_marks_it_partial_and_releases_the_guitar`, `reads_settings_and_all_35_chunks_for_verified_and_unverified_firmware`. |
| Rig Check 4.2–4.5 own bytes, model audition, trim and tuning edit | Scoped full/difference upload, readback and restoration under the step. Listening answers and report comparisons remain distinguishable. | `live_steps_restore_and_never_store`, `active_tuning_uses_a_different_offset_and_restores_the_start`, full parity fixture. |
| Rig Check 5.1, 5.3, 5.4 own-byte store, edit-and-restore, Sync | Scoped identity preflight, reopened preflight if already allowed by the procedure, selected-slot read, upload, acknowledge/timeout, verification and return. Existing silent-timeout stop and no retransmission. | `the_exact_transcript_gets_one_read_only_reclaim_and_then_normal_save_order`, `a_silent_store_is_never_repeated_and_waits_two_minutes`, full parity fixture. |
| Rig Check 6.1 VDI disconnect/reconnect and 7.1–7.2 guided selector and knobs | Scoped Follow setup, observed events, selector verification/readback and return; cancellation and bounded listen/identity fallback. | `silent_notices_use_bounded_intervals_with_no_cable_cue_during_reads`, `stop_during_countdown_listen_or_identity_read_never_starts_another_check`, `guided_recall_keeps_valid_motion_advisory_but_saves_mixed_and_checksum_stops`. |
| Rig Check 6.2 guard, continuation revalidation, pending recovery restore and cleanup-only exits | Runner resume/revalidation/recovery/cleanup phases contain scoped Variax identity, compare, restore and checked release. PODxt halves use the #331 shared PODxt wrapper; on the audit base they only had the runner context. | `crash_restore_cleans_up_both_interfaces_and_keeps_state_pending_if_release_fails`, `failed_usb_release_preserves_manual_recovery_before_any_follow_up_device_access`, `final_guard_refuses_to_upload_unsaved_edits_over_a_changed_saved_slot`. |
| Family identity/settings/bank names and low-level listen/bridge; `procedures::{identify, identify_reported, identify_for_save_preflight, identify_after_save_preflight_reopen, read_settings, read_settings_checked}` | Scoped transport and typed family identity, incomplete/orphan/no reply, retries and supported-identity check; matched metadata and bank-name replies; session and bridge events. Callers own the link. | `startup_incomplete_second_identity_reports_retry_without_starting_sweep`, `read_sends_exactly_the_authorized_sequence`, `listen_only_adds_session_on_and_off_and_is_capped`. |
| Family `read_buffer`, `read_unmodified`, `return_to_preset`, `span_read::{read_spans, read_selected_spans, read_active_spans, read_span}` | Family span and selection observations including attempts, retry, timeout, cancellation before a next span or resend, returned image check and cleanup. | `cancellation_between_spans_preserves_the_in_flight_reply_and_cleans_up`, `a_dropped_byte_retries_the_same_span_after_100_ms_and_delivers_only_the_good_reply`, `cancelled_recall_cleans_up_before_a_separate_checked_return`. |
| Family `backup::{read_full_library, read_full_library_in_session, refresh_library}`, `read_library` and both sweep variants | Metadata/settings and bank-name totals, complete/partial results, selection, match ambiguity and checked return, protocol cleanup. Native descriptor release uses the enclosing owner. | `checked_sweep_keeps_failure_return_and_release_distinct_on_the_same_wire`, `library_reads_all_presets_and_names_in_order_then_restores_and_releases`. |
| Family `backup::provenance::capture_library` | Detached API exercised by fakes only in this tree. Its sweep can use an enclosing observer. Its adapter-owned open, continuity/clean-position checks, checked release and late cancellation lack a dedicated app-scoped lifecycle. | `seals_both_coverage_modes_after_the_same_link_releases_under_the_rig_lock`, `refuses_replacement_during_capture_and_during_checked_release`, `refuses_partial_malformed_or_cancelled_sweeps_and_attempts_return`. Gap #333 Lane 5 with Lane 1 for transport when wiring a caller. |
| Family `follow`, `follow_reporting_cleanup`, `follow_reporting_preflight`, `follow_window`, `follow_action` | Typed setup/listen, blocked route, classified events, discard, disconnect, cancel and protocol cleanup. App workers own any descriptor/retained input release. | `follows_knobs_presets_and_notices_in_wire_order_with_no_domain_sends`, `cancel_while_idle_closes_the_session_and_releases_the_bridge`, `disconnect_attempts_both_cleanup_sends_and_preserves_all_failures`. |
| Family `procedures::{send_buffer, send_buffer_verified, store_verified, store_once, store_once_observing, store_and_reload, store_and_reload_observing}`; `write::{audition, edit, store, store_checked, store_observing_commit, rename_bank}` | Transaction scope from calling worker; upload or difference, DSP/session release, store/rename acknowledgement, silence or rejection, verified readback for checked variants. Some caller-local exits aggregate as failed/stopped rather than a family cancellation subevent. | `every_difference_reply_is_read_before_the_next_write_and_store_gets_its_own_reply`, `stop_mid_transfer_terminates_sysex_without_storing`, `store_checked_identifies_silent_timeout_only_after_cleanup_sends_succeed`, `bank_name_reply_validation_and_timeout_keep_cleanup_order`. |
| Family `slot_read::read_slots`, `firmware_read::read_current_program` and offline `replay_current_program` | Scoped slot request/reply, timeout and typed cancellation with cleanup when a caller installs an observer. Owner slot probe has no app scope. Firmware read has a Rig Check worker scope; offline replay reads local evidence only. | `cancelling_a_slot_wait_records_the_reason_and_keeps_cleanup_order`, `silence_and_unterminated_frames_time_out_and_close_the_session`, `a_malformed_program_chunk_retries_and_cleans_up_without_a_partial_result`. |
| Family `string_levels::{read_ram, with_temporary_edit}` and `Edit` set/restore/request_store | Editor worker scope; RAM response, verification, restore and single store-send result. The family doesn't assert a received store acknowledgement for that request. User level data stays out of the session log. | `verified_read_skips_notices_and_closes_the_session`, `cancellation_and_failed_set_both_restore_the_original`, `one_store_request_after_verified_ram_even_if_caller_tries_twice`. |
| Family Linux driver `check` / `restore` | Runs under the native USB checked open/release or passive binding caller. The final checked release is observed; individual binding samples, reattach attempts and delays are only in existing diagnostic text. | Family `driver` fake binding tests, including `leaves_an_unexpected_driver_in_place`. Gap #324 Lane 1 with Lane 5 for the shared driver classification. |

#### Standalone owner tools

These are separate binaries or scripts. They currently use private captures,
stdout or local report logs. They have no Workbench session-log operation
scope, even when they call the same observable family API. Existing raw
captures are protocol evidence and can contain names, byte payloads, paths,
attachment identifiers and errors. Keep that evidence local. For #320
coverage beyond the packaged apps, instrument the command boundary and its
existing checked cleanup with a bounded, typed sink. Preserve the approved
sequence and treat any paths that only drop a descriptor as a separate owner
review.

| Entry points and decisions | Current record and missing evidence | Offline fixtures / follow-up |
| --- | --- | --- |
| `variax-probe variax identity/read/listen/library`, including library sweep and return | Private `Capture` plans, replies and library files. No JSONL command admission, route, retry, timeout, cancellation or finish correlation. | Parser and shared Variax protocol tests. #333 Lane 5. |
| `variax-probe podxt read/listen/library/packs/status/tuner`, `channel`/`channel-test` and optional expected start/return, `stomp-test`/`live-test` including `run-live-test` and its `--print` route | Private `Capture` plans, replies, comparisons, and action/undo results; `--print` is offline. No operation records or complete per-command tool fixtures. | Parser and shared PODxt tests for sends, verification and cleanup. #333 Lane 5 with PODxt family owner. |
| `variax-probe podxt release-variax-control`, `linked-variax-model-test`, `run-linked-recall` and its lock path | Private reason and captures. Linked recall invokes distinct probe subprocesses, compares captures, and traps early termination to attempt an existing return. Missing cross-command correlation and scripted entry-point logging evidence. `plan-linked-recall` emits text only. | Parser and family commands have offline tests. #333 Lane 5 with Lane 1 for the lock path. |
| `variax-probe podxt variax-notices` and `passive-ingress-probe observe` | Existing separate raw-MIDI and USB notices, signal/lease-yield branches and checked release in private output. No shared scope or typed standalone sink. | `exact_sequence_and_single_orphan_tail_resend`, `cancellation_and_errors_send_both_off_messages_before_release`, `decoded_routes_overlap_and_cancel_with_the_waiter_pending_through_both_releases`, `protocol_driver_and_alsa_failures_remain_visible_and_all_cleanup_is_attempted`. #333 Lane 5 with Lane 1 for ingress and lease. |
| `podxt-recall-evidence --owner-run` on Linux or macOS | Stdout route, state, comparisons and checked finish. No Workbench scope. | Shared scripted family readback and native route components. #333 Lane 5 with PODxt and transport owners. |
| `variax-reso5-test` stage-1/stage-2, full-read, slot-read | `--check` preflight is offline. Live stages use typed confirmation and trace files with raw transport, claim, result and cleanup text. Missing bounded operation and release record. | `both_stages_use_the_original_full_edit_sequence_and_read_back`, `interrupted_transfer_terminates_sysex_and_attempts_all_cleanup`, full-read and slot-read procedure scripts. #333 Lane 5. |
| `variax-reso5-test` store ladder, any-selection, diff-listen and listen-list | Private trace of typed confirmations, Enter/play and return decisions, cancel, acknowledgement or timeout, verification and cleanup. No structured scope spanning these decisions. | Store and selection fake suites, including `refuses_unconfirmed_write_without_upload_and_switches_back_after_cancelled_upload`. #333 Lane 5. |
| `tools/podxt-macos-coexistence.rs` | Offline model of a transport, including selection/approval, open, preflight, optional activation, checked close and publication. No native executable device entry point here. | `read_only_fresh_zero_closes_without_activation`, `host_refusal_is_once_and_close_failure_is_kept`, `accepted_activation_with_close_error_stops_before_observation`. |

The remaining UI evidence gaps in the first table are assigned to Lane 5 in
#333. Native picker and packaged verification belong to #320 owner
acceptance. Session serialization uses typed dispositions, catalogue IDs,
booleans, route and protocol enums. No report name, path, serial, raw
payload, confirmation phrase, answer or free-form error crosses the log
boundary. The existing reports and probe captures have their own formats.

For #332, promote explicit run-driving decisions to INFO, including consent,
Run/Skip/Stop, guided advance/retry, listening, save confirmation and
recovery. Those decisions explain later device activity and occur at human
pace. INFO uses capacity reserved from TRACE/DEBUG traffic. The overall
queue can still fill and the public WARN threshold still excludes INFO.
Routine review, preview and picker interaction can stay TRACE. Add a
paused-writer test for an explicit decision emitted during saturation if
the Gatekeeper approves the level change. Decision severities are unchanged
in this audit.
