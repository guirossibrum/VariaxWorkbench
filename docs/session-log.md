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

### Lane 2 audit of shared UI and HD500X (#333)

Reviewed the production handlers for pointer activation and drag, keyboard
navigation and commits, selection, dialogs, and picker results. The action IDs
above are closed values. Widget labels, preset and file names, paths, serials,
raw file or device data, and error text stay outside these records.

| Surface and input | Record and disposition | Offline evidence |
| --- | --- | --- |
| Alternate tuning Enable, Presets, Lock, Reset, Flatten and Sharpen via pointer or focused activation | `tuning_enable` and `tuning_mix_lock` carry old/new booleans. The other four record command activation. All are accepted widget proposals. | `tuning_panel_reports_neck_drags_and_the_table_controls` asserts the exact action IDs and switch values. |
| Tuning shift, mix and detune via numeric entry, step or drag, and the neck's pitch lanes via pointer | `tuning_shift_field`, `tuning_shift_lane`, `tuning_mix` and `tuning_detune` carry string and bounded old/new values. Enter commits a valid edit. Escape abandons numeric entry. Tab and Shift+Tab move focus. | `tuning_keyboard_edit_redacts_invalid_old_value_and_repaint_and_cancel_are_silent`, `tuning_focus_loss_with_an_unrelated_enter_does_not_claim_keyboard_provenance`, `clipped_tuning_controls_follow_tab_focus_in_both_directions`, `tuning_twelve_string_mode_shows_optional_values_and_reports_edits`, and the neck-drag fixture above. |
| Body click, pickup click and double-click, pickup move and rotate including fine drag | `body_select`, `pickup_select`, `pickup_enable`, `pickup_position` and `pickup_angle` describe accepted commands or bounded proposals. | `body_canvas_clicks_select_toggle_and_can_be_inert` and `body_canvas_drag_reports_move_rotate_and_clamp` assert the records. |
| Tuner Digital/Analog, Space or Enter on the focused option, Left/Right selection, Tab/Shift+Tab, Escape and title Close | Only a mode change emits `tuner_view` with old/new mode and applied or preference-write failure. Stop returns to the PODxt worker's `stop_tuner` cancellation record. Terminal Dismiss returns to the editor's `dismiss_tuner` acceptance record. | `keyboard_cycles_activates_and_returns_focus_after_stop` asserts exactly two mode records across focus traversal and both commands. `view_preference_is_shared_and_persisted_without_session_actions` and `tuner_view_pointer_change_is_trace_and_does_not_duplicate_tuner_commands` cover persistence failure, pointer and level filtering. PODxt's `tuner_pairs_use_receipt_time_and_escape_waits_for_worker_release` and `tuner_close_requests_stop_and_cleanup_error_survives_attachment_loss` cover the caller behavior. |
| Generic Switch, Selector, Knob, slider, chain, toolbar, tab and dialog chrome, including drag, numeric entry, focused activation and Escape | Values, response provenance and dialog decisions return to the family or shell producer. Connection rows and buttons likewise return shell intents. | `switch_and_slider_seams_report_the_acting_widget_without_emitting_owner_events`, `configured_slider_retains_the_native_numeric_editor`, `selector_seam_uses_the_chosen_item_and_only_reports_changed_options`, `enter_edits_a_knob_as_text_and_escape_cancels`, and `dialog_focuses_the_safe_button_escape_cancels_and_enter_confirms`. See the shell audit for connection actions. |
| HD Edit file Open, Save copy, Save copy and continue, picker accept/cancel, blocked save, and read/write outcome | `hd500x_editor` file command, picker decision and completion on one operation. Accepted reads and writes also emit `operation_finished`; a write failure remains visible with the WARN filter. Shell Open routes by content. Shell Save and Save As record shortcut or toolbar intent and delegate the same HD copy path. | `hd_file_frames_log_pointer_keyboard_and_picker_outcomes_with_identical_saved_bytes` pairs UI and terminal events, exercises read failure and copy collision, checks TRACE and WARN output and compares saved bytes. `app_open_routes_files_by_content_and_ignores_misleading_suffixes` covers shell routing. |
| HD library selection, FX slot, effect enable, setlist and preset selectors, and child extraction | `library_entry`, `effect_slot`, `effect_enabled`, `setlist_index`, `preset_index` and `extract_preset` record bounded index/value or result. A drag correlates its changes. Reselection that resets controls is applied. | `session_log_records_actual_hd_button_switch_and_drag_without_repaint_events`, `hd_file_frames_log_pointer_keyboard_and_picker_outcomes_with_identical_saved_bytes` and `hd_bundle_frames_log_extraction_and_keep_the_parent_bytes`. |
| HD reverb options panel, model target menus, fixed default replacement buttons and Apply for admitted distortion/dynamics/reverb defaults | `reverb_defaults_panel` and `default_model` record explicit panel/menu activation, model IDs and the replacement result. Passive popup dismissal is presentation only. | `hd_editor_explicit_default_replacements_stages_reverts_saves_and_guards_quit` exercises the model changes and offline workflow. The shared HD logging handlers map these activations to the bounded schema. |
| HD recovered type-1, mapped and numeric selectors, sliders and Apply | `type1_selector`, `mapped_selector`, `numeric_selector` and `parameter` record catalog indices and bounded old/new values. Apply records the mutation result independently of slider staging. | The HD file frame log fixture covers pointer, keyboard and Apply/NoOp. `hd_editor_numeric_control_updates_only_its_traced_value_offline` and `hd_editor_mapped_type1_control_updates_its_traced_value_offline` check byte scope. |
| HD type-8/9/10/11/12/13/19 options, editor Apply/Discard, close-dialog Apply/Discard/Keep editing and dirty-file Discard/Keep editing | `choice` records the menu activation, staged ordinal, model/key/slot, old/new values, surface and result. Dirty-file choices use `discard_unsaved` and `keep_editing`. Save and continue uses `save_and_close`. | `hd_staged_choices_log_close_decisions_and_ignore_disabled_options` asserts representative JSON, redaction and close decisions. The individual `hd_type*` frames check each choice family's behavior and offline byte writes. |

The gallery is a standalone development binary with no session-log startup.
Its Outline, twelve-string preview, artwork and demonstration choices are
outside packaged Workbench acceptance. Disabled controls and focus-only or
repaint motion have no action records. HD500X has file operations only. Its
frames assert zero fake device calls.

Remaining work under #320:

- Lane 2 with Lane 3: carry logical pickup slots through the shared artwork
  producer. At present the Variax caller can reorder or compact the sprite
  slice, while the log labels its indices as first/second. Correlate the final
  neck-drag release value with the family outcome when the release itself
  supplies a different semitone.
- Lane 2: extend HD500X JSON assertions across model defaults and choice
  branches beyond the representative frames.
- Lane 4: add originating input to PODxt Stop/Dismiss owner records for
  Escape and title Close.
- Gatekeeper: verify native picker and log-profile acceptance in the packages.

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
