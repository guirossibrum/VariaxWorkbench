#!/usr/bin/env bash
# Owner-run only. All device operations happen in the Workbench window.
set -eu

usage() {
    cat <<'HELP'
Usage: owner-checks.sh --dry-run
       owner-checks.sh --run NEW_REPORT_DIRECTORY

Covers Variax 600, PODxt Live and shared desktop checks on Linux or macOS.
Use the script shipped with the owner USB package. Dry-run lists the
ordered checks without starting Workbench or writing files. Run launches
Workbench once and saves one report in a new private directory.
HELP
}

case "${1-}:$#" in
    --help:1|-h:1) usage; exit 0 ;;
    --dry-run:1) dry_run=1 ;;
    --run:2) dry_run=0 ;;
    *) usage >&2; exit 2 ;;
esac

script_dir=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd -P)
inventory="$script_dir/switch-state.md"
cli="$script_dir/variax-workbench"
gui="$script_dir/variax-workbench-gui"
if [[ "$script_dir" == */Contents/Resources ]]; then
    cli="$script_dir/../MacOS/variax-workbench"
    gui="$script_dir/../MacOS/variax-workbench-gui"
elif [[ "$dry_run" == 1 && ! -f "$inventory" ]]; then
    inventory="$script_dir/../docs/switch-state.md"
fi

platform=$(uname -s)
failed=0
report() {
    printf '%s\n' "$*"
    if [[ "$dry_run" == 0 ]]; then
        printf '%s\n' "$*" >&3
    fi
}

ask() {
    printf '%s [yes/skip] ' "$1"
    IFS= read -r reply && [[ "$reply" == yes ]]
}

if [[ "$dry_run" == 0 ]]; then
    case "$platform" in
        Linux|Darwin) ;;
        *) printf '%s\n' 'Use the Linux or macOS owner USB package.' >&2; exit 2 ;;
    esac
    if [[ ! -x "$gui" || ! -x "$cli" || ! -f "$inventory" || ! -t 0 ]]; then
        printf '%s\n' 'Run interactively from the owner USB package with its app, CLI and switch inventory.' >&2
        exit 2
    fi
    umask 077
    mkdir -- "$2"
    report_dir=$(CDPATH= cd -- "$2" && pwd -P)
    exec 3>"$report_dir/report.txt"
    trap 'report "Run interrupted. Unlisted checks were not completed. Close Workbench from its window after any active operation finishes."; exit 130' INT
    if ! version=$("$cli" --version); then
        report 'Could not read the packaged CLI version.'
        exit 1
    fi
    report "Workbench $version"
    if ! ask 'Confirm Workbench is closed and the only test rig connected is a Variax 600 linked to one PODxt Live'; then
        report 'Run skipped. Workbench was not launched.'
        exit 0
    fi
    printf '\n%s\n' 'Before launch, select a known saved sound on the Variax and note the PODxt channel. Watch the connection window as startup reads the libraries. If the first-backup dialog appears, leave it open for the first check. If the guide skips that check, use Skip in the dialog to continue.'
    if ! ask 'Ready to launch Workbench'; then
        report 'Run skipped. Workbench was not launched.'
        exit 0
    fi
    (cd "$script_dir" && exec "$gui" </dev/null >/dev/null 2>&1 3>&-) &
    app_pid=$!
    report 'Session start | Launched Workbench once. Keep this window open until the final Quit check.'
else
    report 'Session start | Launch Workbench once and watch the initial connection window.'
fi
report "Variax 600 and PODxt Live owner checks | $platform | #697 Operations #2"
report 'Results cover the stated observations. Skip unavailable checks and keep the app open between areas.'

result() {
    report "$1 | $issues | $label | $2"
}

switch_open() {
    awk -F'|' -v name="$1" '
        $2 == " `" name "` " { count++; state = $5 }
        END { exit !(count == 1 && state == " open ") }
    ' "$inventory"
}

available() {
    local switch_name
    for switch_name in $1; do
        if ! switch_open "$switch_name"; then
            result skipped "$switch_name is closed or missing. Needs authorization and a matching build."
            return 1
        fi
    done
}

require_app() {
    if ! kill -0 "$app_pid" 2>/dev/null; then
        report 'Workbench exited before the final Quit step. Unlisted checks were not completed.'
        exit 1
    fi
}

list_logs() {
    local issues='#320 #387 #598' label='List local Workbench session logs'
    if [[ "$dry_run" == 1 ]]; then
        result planned 'Optional offline CLI listing while Workbench stays open.'
        return
    fi
    require_app
    if ! ask 'List local Workbench session logs in the terminal'; then
        result skipped 'No go-ahead.'
    elif "$cli" diagnostics logs; then
        result observed 'The offline CLI listing completed.'
    else
        result owner-flagged "Log listing exited with status $?."
        failed=1
    fi
}

owner_check() {
    local issues=$1 label=$2 switches=$3 mode=$4 actions=$5 expected=$6
    if ! available "$switches"; then return; fi
    if [[ "$dry_run" == 1 ]]; then
        result planned "Do: $actions Pass: $expected"
        return
    fi
    require_app
    printf '\n%s\nDo: %s\nPass: %s\n' "$label" "$actions" "$expected"
    if [[ "$mode" == change ]] && ! ask 'Proceed only with the approved starting state and restoration procedure'; then
        result skipped 'No go-ahead for this change.'
        return
    fi
    printf 'Did the stated pass condition occur? [yes/no/skip] '
    if ! IFS= read -r reply; then reply=skip; fi
    case "$reply" in
        yes) result pass 'Owner confirmed the pass condition.' ;;
        no) result owner-flagged 'Pass condition did not occur. Add details before sharing.'; failed=1 ;;
        *) result skipped 'No result supplied.' ;;
    esac
}

read_switches='G1_OS_DISCOVERY_LOCKED G2_IDENTITY_REQUEST_LOCKED G3_CURRENT_SETTINGS_READ_LOCKED'
edit_switches="$read_switches G6_EDIT_BUFFER_WRITE_LOCKED"
store_switches="$edit_switches G7_STORE_RESTORE_LOCKED"

report '[Variax 600]'
owner_check '#512' 'First backup offer during startup' "$read_switches G5_DEVICE_CHECK_BACKUP_LOCKED" change \
    'If the first-backup dialog opened, check its device list. To test Back up, select both families and click Back up to another folder… and choose a fresh folder. To test Skip, click Skip and continue with the other checks. If no dialog appeared, skip this step. Keep existing preferences and backups.' \
    'One dialog lists both verified families. Back up shows running progress and a per-family result with counts and folder, or Skip dismisses the dialog and startup continues. Note which choice you tested.'
owner_check '#421 #454 #571 #635' 'Startup library and playing sound' "$read_switches" observe \
    'Watch the initial connection window, then select the Variax tab. Browse the guitar library and play a note after the read. Compare the selected position and sound with the preset you noted before launch.' \
    'The library shows 60 presets. The read finishes quietly and playback returns on the starting sound. On Mac, guitar progress remains visible and the connection window waits for both libraries.'
owner_check '#399 #435' 'Read and save a copy of the current guitar model' "$edit_switches GET_EDIT_BUFFER_PLAYBACK_LOCKED" change \
    'On the Variax tab, open Guitar actions → Read current model from guitar…. Let the read finish, then choose Save As and write a fresh .vwm file. Compare the editor model with the sound playing on the guitar.' \
    'The editor opens the current model, the new file is saved, and playback matches the working sound you started with.'
owner_check '#153' 'Full guitar program backup' "$read_switches G5_DEVICE_CHECK_BACKUP_LOCKED G5_FULL_BACKUP_READ_LOCKED" change \
    'Open Tools → Device check…. Under the Variax backup options, choose Yes, back up all program bytes if offered and use a fresh folder. Let the sweep finish before using the guitar selector.' \
    'The report shows all 60 programs captured and the guitar returns to its starting preset. A missing full-backup option is Skip.'
owner_check '#399 #454 #463' 'Download the guitar library and save a backup bundle' "$edit_switches REFRESH_PLAYBACK_LOCKED BACKUP_BUNDLE_LOCKED" change \
    'On the Variax tab, open Guitar actions → Download from guitar… and approve the read. After it finishes, use Save Backup Bundle… and a fresh destination.' \
    'The read finishes with 60 presets, playback returns to the original sound, and the backup bundle is saved.'
owner_check '#202 #240 #275 #315 #456 #551 #561 #582' 'Follow and reconnect the guitar' "$read_switches" observe \
    'Use a clean Variax tab and enable Follow selector. Turn the guitar selector quickly, then move the tone control and try an alternate tuning. When the rig is idle, reconnect VDI and wait for the connection window to finish.' \
    'The displayed slot follows the sound. Controls and tuning status follow the guitar, the correct library returns, and the connection window closes without a lingering error.'
owner_check '#321 #433 #434 #568' 'Offline tab and cancellation during a read' "$read_switches" observe \
    'Start Download from guitar…. While it runs, switch to Home and open an offline editor. Return to the connection window and cancel the read. Once idle, start a separate read and try closing its tab. Keep the app open.' \
    'The window and offline editor respond, the requested read stops, any other active load continues, and the guitar can reconnect after cleanup.'
owner_check '#204 #400 #431 #511' 'Audition a live body or pickup change' "$edit_switches VARIAX_LIVE_EDIT_SEND_LOCKED" change \
    'On the live Variax tab, use an expendable working sound with Follow selector active. Play while you choose a different body on Bodies, then change pickup position and tone on Pickups. Return to the original preset without storing.' \
    'You hear each change in order, the controls and menus remain stable, and Follow stays connected. Return to the original sound succeeds.'
owner_check '#402 #463 #469' 'Cancel an audition and preserve a Follow draft' "$edit_switches LIBRARIAN_AUDITION_LOCKED FOLLOW_DRAFT_REPLAY_LOCKED" change \
    'In the Variax librarian, audition a disposable copy and cancel when prompted to apply it. Make a temporary edit in the live tab, move the guitar selector, and choose Cancel when the unsaved-change prompt appears.' \
    'Cancelling the audition restores the prior sound. Cancelling the Follow transition keeps the intended draft and its matching sound.'
owner_check '#178 #205 #436' 'Write one Custom model and restore it' "$store_switches WRITE_TO_DEVICE_LOCKED" change \
    'Use the approved #178 backup and restoration plan. On the Variax tab, edit the approved Custom slot and select Write to device. Confirm the write in the app, recall the slot, then use Read unmodified from device. Restore the original using its separate confirmation.' \
    'The recalled and re-read slot contains the approved change, and the restored slot matches the starting sound.'
owner_check '#205 #436 #463' 'Sync one approved guitar change' "$store_switches SYNC_TO_DEVICE_LOCKED" change \
    'With the approved backup and restoration ready, edit the test slot and open Sync. Select only that slot and confirm its write. Use the approved #463 stop procedure only after the save is confirmed, then restore the original.' \
    'Sync stores the selected change, a supported stop settles on the playing sound, and restoration returns the original. Skip if the stop or restore was not authorized.'
owner_check '#461' 'Store a bank name and restore it' "$store_switches BANK_NAME_STORE_LOCKED" change \
    'In the Variax bank name menu, use Write bank name to device… for the approved test bank. After the write finishes, reconnect the rig without closing Workbench and use Read unmodified bank name…. Use the approved store procedure to restore the original.' \
    'The temporary name appears after the fresh read and the original name returns after restoration.'
owner_check '#206 #461' 'Verify and restore global string levels' "$store_switches APPROVED_STRING_LEVEL_READ APPROVED_STRING_LEVEL_EDIT APPROVED_STRING_LEVEL_STORE" change \
    'On the supported Linux Variax tab, open Guitar actions → String Volume Setup…. Adjust an approved test level, click Cancel, and reopen the dialog. For the save portion, use the approved #461 save and restore procedure while keeping Workbench open.' \
    'All six levels appear. Cancel restores the previous values, and a separately approved save persists on reconnect before restoration.'

podxt_read_switches=$read_switches
if [[ "$platform" == Linux ]]; then
    podxt_read_switches="$podxt_read_switches PODXT_DIRECT_USB_APPROVED"
fi
podxt_edit_switches="$podxt_read_switches G6_EDIT_BUFFER_WRITE_LOCKED"
podxt_store_switches="$podxt_edit_switches G7_STORE_RESTORE_LOCKED"

report '[PODxt Live]'
owner_check '#306' 'Read the playing PODxt tone' "$podxt_read_switches" observe \
    'On the PODxt Live tab, click Read playing tone and wait for the read to finish. Compare the shown tone and channel to the PODxt display.' \
    'The editor shows the playing tone and channel with no read error.'
owner_check '#397 #419' 'Refresh and import the PODxt library' "$podxt_edit_switches G5_FULL_BACKUP_READ_LOCKED" change \
    'On the PODxt Live tab, click Refresh and approve the read. During loading, move the guitar selector once. After completion, open Tone Locker, choose Read full library if the saved bank is not already available, and compare the saved slot with the playing tone in Live.' \
    'Loading completes after the selector change. The saved slot and any edited playing tone appear in their expected views.'
owner_check '#275 #306 #390' 'Follow PODxt controls and reconnect' "$podxt_read_switches NOTIFICATION_READS_APPROVED" observe \
    'With a clean Live tab, use the pedal and change a channel on the PODxt. With no operation running, reconnect USB, wait for the connection window and repeat a channel change.' \
    'The displayed channel and changed controls follow the PODxt before and after reconnect.'
owner_check '#424 #443 #575 #590' 'Observe the initial packaged connection and recovery' "$podxt_read_switches" observe \
    'Use your observation from the one launch at the beginning. When the rig is idle, reconnect USB and watch both device tabs in the connection window. Keep Workbench open.' \
    'Initial connection finishes with no false firmware warning, and both device tabs recover after USB reconnect. A second app launch is outside this run.'
if [[ "$platform" == Linux || "$dry_run" == 1 ]]; then
    owner_check '#581' 'Linux USB permission settling' "$podxt_read_switches" observe     \
    'On Linux, reconnect the idle PODxt Live USB cable and watch the connection window without pressing Retry.'     \
    'The PODxt Live tab reconnects without a permission error or manual Retry.'
else
    report 'skipped | #581 | Linux USB permission settling | Requires Linux.'
fi
owner_check '#391' 'Tap, EQ and direct controls' "$podxt_edit_switches DIRECT_EDIT_LOCKED" change \
    'On an expendable tone in the Live tab, use Tap, adjust one EQ control while playing, and compare the knobs shown for two effect models. Reload the original tone without storing.' \
    'Tempo responds to Tap, the EQ change is audible, and each model shows its own controls.'
owner_check '#583' 'Select the already-playing tone' "$podxt_edit_switches AUTOMATIC_DRAFT_REPLAY_APPROVED" change \
    'In Live, play continuously and click the current channel. Then select a different saved channel and return to the original.' \
    'Clicking the current channel does not cut sound. The other channel does switch sounds.'
owner_check '#402 #573' 'Audition a Tone Locker file' "$podxt_edit_switches EDIT_BUFFER_SEND_APPROVED" change \
    'In Tone Locker, select an expendable file tone and click Preview. Play a note, then return to Live and reselect the starting channel.' \
    'You hear the file tone during audition and the prior sound after reselecting the starting channel. Tone Locker remains usable.'
owner_check '#390 #438 #447' 'Save one approved PODxt Tone' "$podxt_store_switches STORE_OWNER_APPROVED NOTIFICATION_READS_APPROVED DIRECT_EDIT_LOCKED" change \
    'In Live, edit an approved test slot until its modified marker appears. Save the Tone on the PODxt itself. Wait for the editor to refresh, then restore the original with its separate approval.' \
    'The editor updates the saved name and clears the modified marker after the save notice.'
owner_check '#438' 'Save one approved PODxt FX setup' "$podxt_store_switches NOTIFICATION_READS_APPROVED SETUP_STORE_OWNER_APPROVED" change \
    'Keep Live visible. Save an FX setup on the PODxt in the approved test slot, then restore the original using the approved procedure.' \
    'The name in the editor refreshes after the hardware save and shows the original after restoration.'
owner_check '#573' 'Sync one approved Tone Locker change' "$podxt_store_switches PODXT_REPLACEMENT_STORE_OWNER_APPROVED" change \
    'In Tone Locker, select the approved test slot, open Sync and confirm only that change. Compare the saved slot, then restore the original using the approved procedure.' \
    'The selected slot contains the intended saved tone and restoration puts the original back.'

report '[Shared desktop, files and logs]'
owner_check '#310 #587' 'Home and connection window' "$read_switches" observe \
    'Open Home. Inspect the Connected and Supported cards. Hide the connection window and use Detect devices on Home to open it again.' \
    'Cards have the expected Live and Offline choices without duplicates, and the window resumes showing connection state.'
if [[ "$platform" == Darwin || "$dry_run" == 1 ]]; then
    owner_check '#280' 'Variax editor fits the Mac laptop display' '' observe     \
    'On the Mac laptop at your usual scaling, open the Variax tab and inspect the toolbar, parameters and a dialog.'     \
    'The editor fits and the major controls and dialogs remain reachable without moving the window offscreen.'
else
    report 'skipped | #280 | Variax editor fits the Mac laptop display | Requires the Mac laptop display.'
fi
if [[ "$platform" == Linux || "$dry_run" == 1 ]]; then
    owner_check '#428' 'Hyprland workspace switch' '' observe     \
    'On Hyprland, switch to another workspace and back, then click a different editor tab. Skip on another desktop.'     \
    'Workbench repaints and accepts input after returning.'
else
    report 'skipped | #428 | Hyprland workspace switch | Requires Linux with Hyprland.'
fi
owner_check '#241 #289 #402 #584' 'File opening, Save As and replacement Cancel' '' observe \
    'From Home, open an offline Variax tab and use disposable copies. Open a model in the same tab, place it in a library position and choose Save As. Leave the file dialog up briefly. On Mac, choose an existing disposable filename, then Cancel at the replacement confirmation.' \
    'Opening stays in the same window, the placed model is visible, and Save As works with a new name. The app responds after cancelling and the existing file stays intact.'
owner_check '#342 #411 #455 #585 #586 #638' 'Shared header, tuning labels and offline tab close' '' observe \
    'Open offline tabs for both families and resize the window from wide to narrow. In Variax Tuning, toggle Enable and inspect the symbols. Modify disposable content and click the tab close button. Test Cancel, then Save As to a fresh file or Discard on that tab.' \
    'Header position stays consistent, the compact PODxt header has no empty row, tuning labels remain readable, and a dirty or unverified tab shows the correct close prompt and honors the chosen action.'
owner_check '#321 #433' 'Device Check stays responsive' "$read_switches G3_DEVICE_CHECK_READ_LOCKED" observe \
    'Open Tools → Device check… and approve a read-only current-settings check. Move the window while it runs. Once idle, start a separate approved read and test closing its tab, keeping Workbench open.' \
    'The window stays responsive, finishing or closing releases the connection, and the next connection verifies.'
owner_check '#512' 'Check that Skip stays dismissed during this session' "$read_switches" observe \
    'If you chose Skip at startup, review what happened after the idle USB reconnect earlier in the guide. From Home, confirm both device cards are verified again. If you chose Back up or did not reconnect, skip this check.' \
    'The backup offer stays dismissed when both devices reconnect. Whether Skip is remembered after a later app launch is outside this run.'
list_logs
owner_check '#320 #387 #598' 'Export and inspect the current session log' '' observe \
    'Open Help → Help → Diagnostics…. Click Open log folder and Export session log…. Choose a fresh filename. Inspect the export for events from checks you actually ran.' \
    'The folder opens, export succeeds, and useful action and connection records are visible without idle traffic flooding the file. Skip if the session lacks the evidence you need.'
owner_check '#342 #411' 'Cancel Quit with unsaved live and offline tabs' "$edit_switches VARIAX_LIVE_EDIT_SEND_LOCKED DIRECT_EDIT_LOCKED" change \
    'Use expendable working sounds and disposable offline copies. Leave an unsaved edit in a live tab and in an offline tab. Request Quit, then choose Cancel or Keep editing at the first unsaved prompt. Keep the app open until the final step.' \
    'Quit shows the applicable unsaved changes and cancelling leaves both tabs and their edits available.'

report 'skipped | #209 | Native package approval and startup | Final-release acceptance is outside this owner USB run.'
report 'skipped | #98 #118 | In-app recording | Retired under #702.'
report 'Untested on hardware in this runner | Device families outside the Variax 600 and PODxt Live rig.'

report '[End of session]'
if [[ "$dry_run" == 1 ]]; then
    report 'planned | #342 #433 | Final Quit and checked cleanup | Quit Workbench at the end. Review the unsaved choices and confirm the window closes cleanly.'
else
    require_app
    printf '\n%s\n' 'Quit Workbench now. Save offline changes to fresh files if you want them, or discard disposable changes. Restore any approved hardware test changes before quitting. Wait for the window to close, then record whether it closed cleanly.'
    printf 'Did Workbench close cleanly? [yes/no/skip] '
    if ! IFS= read -r reply; then reply=skip; fi
    case "$reply" in
        yes)
            if kill -0 "$app_pid" 2>/dev/null; then
                report 'owner-flagged | #342 #433 | Final Quit and checked cleanup | Workbench is still running.'
                failed=1
            elif wait "$app_pid"; then
                report 'pass | #342 #433 | Final Quit and checked cleanup | Owner confirmed clean close.'
            else
                report "owner-flagged | #342 #433 | Final Quit and checked cleanup | Workbench exited with status $?."
                failed=1
            fi
            ;;
        no) report 'owner-flagged | #342 #433 | Final Quit and checked cleanup | Owner reported a close problem.'; failed=1 ;;
        *) report 'skipped | #342 #433 | Final Quit and checked cleanup | No result supplied.' ;;
    esac
    printf 'Report saved to %s/report.txt\n' "$report_dir"
fi
exit "$failed"
