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
