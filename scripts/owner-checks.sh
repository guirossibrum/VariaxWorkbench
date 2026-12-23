#!/usr/bin/env bash
# Owner-run only. The CLI retains its own route, identity and gate checks.
set -eu

usage() {
    cat <<'HELP'
Usage: owner-checks.sh --dry-run
       owner-checks.sh --run NEW_REPORT_DIRECTORY

Covers Variax 600, PODxt Live and shared desktop checks on Linux or macOS.
Use the script shipped with the owner USB package. Dry-run lists the
checks without starting Workbench or creating any files. Run saves a
report and any read artifacts in a new private directory.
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
if [[ "$script_dir" == */Contents/Resources ]]; then
    cli="$script_dir/../MacOS/variax-workbench"
elif [[ "$dry_run" == 1 && ! -f "$inventory" ]]; then
    inventory="$script_dir/../docs/switch-state.md"
fi

platform=$(uname -s)
rig_ready=0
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
    if [[ ! -x "$cli" || ! -f "$inventory" || ! -t 0 ]]; then
        printf '%s\n' 'Run interactively from the owner USB package with its CLI and switch inventory.' >&2
        exit 2
    fi
    umask 077
    mkdir -- "$2"
    report_dir=$(CDPATH= cd -- "$2" && pwd -P)
    exec 3>"$report_dir/report.txt"
    trap 'report "Run interrupted. Unlisted checks were not completed."; exit 130' INT
    if ! version=$("$cli" --version); then
        report 'Could not read the packaged CLI version.'
        exit 1
    fi
    report "Workbench $version"
    if ask 'Confirm the only connected test rig is a Variax 600 linked to one PODxt Live'; then
        rig_ready=1
    fi
fi
report "Variax 600 and PODxt Live owner checks | $platform | #697 Operations #2"
report 'CLI observations and owner observations cover only the behavior stated on each line.'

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

cli_check() {
    local issues=$1 label=$2 switches=$3 prompt=$4 status
    shift 4
    if ! available "$switches"; then return; fi
    if [[ "$dry_run" == 1 ]]; then result planned "$prompt"; return; fi
    if [[ "$1" == device ]]; then
        if [[ "$rig_ready" == 0 ]]; then
            result skipped 'Rig unconfirmed or a previous CLI operation failed.'
            return
        fi
        prompt="Close the desktop editor first. $prompt"
    fi
    if ! ask "$prompt"; then
        result skipped 'No go-ahead.'
        return
    fi
    if "$cli" "$@"; then
        result observed 'CLI completed successfully.'
    else
        status=$?
        if [[ "$1" == device ]]; then
            result owner-flagged "CLI exited with status $status. Further device checks stopped."
            rig_ready=0
        else
            result owner-flagged "CLI exited with status $status."
        fi
        failed=1
    fi
}

owner_check() {
    local issues=$1 label=$2 switches=$3 mode=$4 prompt=$5
    if ! available "$switches"; then return; fi
    if [[ "$dry_run" == 1 ]]; then result planned "$mode. $prompt"; return; fi
    if [[ "$rig_ready" == 0 && "$mode" != offline ]]; then
        result skipped 'Rig unconfirmed or a previous CLI operation failed.'
        return
    fi
    if [[ "$mode" == change ]] && ! ask "Start $label using the linked issue's approved starting state and restoration procedure"; then
        result skipped 'No go-ahead for this change.'
        return
    fi
    printf '\n%s\n%s\n' "$label" "$prompt"
    printf 'Did every named observation match? [yes/no/skip] '
    if ! IFS= read -r reply; then reply=skip; fi
    case "$reply" in
        yes) result pass 'Owner confirmed the stated observations.' ;;
        no) result owner-flagged 'Owner reported a mismatch. Add details before sharing.'; failed=1 ;;
        *) result skipped 'No result supplied.' ;;
    esac
}

read_switches='G1_OS_DISCOVERY_LOCKED G2_IDENTITY_REQUEST_LOCKED G3_CURRENT_SETTINGS_READ_LOCKED'
edit_switches="$read_switches G6_EDIT_BUFFER_WRITE_LOCKED"
store_switches="$edit_switches G7_STORE_RESTORE_LOCKED"
output_dir=${report_dir:-NEW_REPORT_DIRECTORY}

report '[Current sound and library]'
cli_check '#399 #435' 'Read the current working sound to a new file' "$read_switches" \
    'Read the current working sound without playing it back?' \
    device download variax --edit-buffer --output "$output_dir/current.vwm" --yes
if [[ "$platform" == Linux || "$dry_run" == 1 ]]; then
    cli_check '#153' 'Capture a full program backup' "$read_switches G5_FULL_BACKUP_READ_LOCKED" \
        'Read all 60 saved programs? The guitar changes presets during this read and attempts to return to the original.' \
        device backup variax --full --output "$output_dir" --yes
else
    report 'skipped | #153 | Capture a full program backup | This CLI procedure requires Linux.'
fi
owner_check '#421' 'Startup publishes the 60-sound library and restores playback' "$read_switches" listen \
    'On Linux or Mac, start with the guitar on a known saved sound. Let the startup library read finish. Check that the editor shows all 60 sounds and listen for the starting sound to return. Confirm both observations.'
owner_check '#435 #571' 'Compare the playing sound with the editor' "$read_switches" listen \
    'Start on a known guitar sound. On Mac compare the editor’s current sound with the saved read. Does the editor open on the same sound the guitar is playing? Skip if the saved comparison is unavailable.'
owner_check '#399 #454 #463' 'Get, Refresh and backup behavior' "$edit_switches GET_EDIT_BUFFER_PLAYBACK_LOCKED REFRESH_PLAYBACK_LOCKED BACKUP_BUNDLE_LOCKED" change \
    'In the editor, verify Get Edit Buffer, quiet Refresh with playback restored afterward, and Save Backup Bundle to a fresh file. This result covers these reads and their playback only.'

report '[Follow and connection]'
owner_check '#202 #240 #275 #315 #456 #469 #551 #561 #582' 'Follow and reconnect the guitar' "$read_switches FOLLOW_DRAFT_REPLAY_LOCKED" observe \
    'With a clean editor, turn the selector and tone controls and check that the sound, selected position, tuning indication and status agree. Reconnect VDI during startup and while following. Check that the library returns, the connection window closes, and Follow resumes. This covers clean Follow only.'
owner_check '#321 #433 #434 #568 #635' 'Startup and read cancellation' "$read_switches" observe \
    'Open an offline editor during startup. Check that both device loads continue and guitar progress stays visible. On a separate library read, try Cancel and then repeat with Close or Quit. Verify the window responds and the connection releases. This records read cancellation only.'

report '[Live editing and storage]'
owner_check '#204 #400 #431 #511' 'Working-buffer audition' "$edit_switches VARIAX_LIVE_EDIT_SEND_LOCKED" change \
    'Use an expendable working sound and keep the original ready to reload. While Follow remains connected, listen to body, pickup and tone changes. Check pickup position, editing order, menus and status. Reload the original sound afterward.'
owner_check '#402 #463 #469' 'Audition and cancel' "$edit_switches LIBRARIAN_AUDITION_LOCKED FOLLOW_DRAFT_REPLAY_LOCKED" change \
    'Use an expendable working sound. Audition a librarian file and cancel to hear the previous sound return. Check that cancelling a dirty Follow transition preserves the expected draft. This does not test stopping Sync.'
owner_check '#178 #205 #436' 'Write one Custom preset and restore it' "$store_switches WRITE_TO_DEVICE_LOCKED" change \
    'Follow the fresh backup and approved restoration procedure in #178. Use the editor confirmations for Write and restore. Verify Read unmodified, recall and restoration. Skip unless both stores are separately approved.'
owner_check '#205 #436 #463' 'Sync one approved change and restore the saved sound' "$store_switches SYNC_TO_DEVICE_LOCKED" change \
    'Follow the approved Sync and restoration procedure for the test slot. Confirm Sync in the editor. For the #463 stop check, stop only after a confirmed save as described on the issue. Skip unless Sync and restoration are separately approved.'
owner_check '#461' 'Store and restore a bank name' "$store_switches BANK_NAME_STORE_LOCKED" change \
    'Use the approved bank-name test in #461. Verify the name persists after restart, then restore the original. Skip if either store lacks approval.'
owner_check '#206 #461' 'Verify and restore global string levels' "$store_switches APPROVED_STRING_LEVEL_STORE" change \
    'On the supported Linux editor, check all six levels and Cancel. Use the separately approved save and restart procedure in #461 before confirming persistence, then restore the original levels.'

report '[Files and display]'
if [[ "$platform" == Darwin || "$dry_run" == 1 ]]; then
    owner_check '#280' 'Variax editor fits the Mac laptop display' '' offline \
        'On the Mac laptop display, open the offline Variax editor at your usual display scaling. Check that the editor fits and that you can reach the main controls, menus and dialogs without moving the window offscreen.'
else
    report 'skipped | #280 | Variax editor fits the Mac laptop display | Requires the Mac laptop display.'
fi
owner_check '#241 #289 #402 #586 #638' 'Variax file and display behavior' '' offline \
    'Use disposable copies. Check same-window Open, Save and Save As, replacement Cancel preserving the original, and placing a sound in a position. Verify close on an unverified dirty tab and check tuning labels, spacing and symbols. Skip if any named behavior cannot be observed on this platform.'

podxt_read_switches=$read_switches
if [[ "$platform" == Linux ]]; then
    podxt_read_switches="$podxt_read_switches PODXT_DIRECT_USB_APPROVED"
fi
podxt_edit_switches="$podxt_read_switches G6_EDIT_BUFFER_WRITE_LOCKED"
podxt_store_switches="$podxt_edit_switches G7_STORE_RESTORE_LOCKED"

report '[PODxt Live current tone and library]'
cli_check '#306' 'Read the current PODxt Live tone' "$podxt_read_switches" \
    'Read current PODxt Live tone settings?' \
    device read-current podxt --yes --json
cli_check '#397' 'Read saved PODxt Live tones and setups' "$podxt_read_switches G5_FULL_BACKUP_READ_LOCKED" \
    'Read the saved PODxt Live library to a new file?' \
    device download podxt --library --yes --output "$output_dir/podxt-library.l6b"
owner_check '#397 #419' 'Refresh and import in the PODxt editor' "$podxt_read_switches G5_FULL_BACKUP_READ_LOCKED" observe \
    'Refresh the library in the PODxt Live editor. Move the guitar selector during the read. Confirm the load finishes and the saved tone and edited working tone appear in their expected places.'
owner_check '#275 #306 #390' 'Follow pedal and channel controls' "$podxt_read_switches NOTIFICATION_READS_APPROVED" observe \
    'With a clean editor, use a PODxt Live pedal and change channels. Check that the screen follows the physical controls. Reconnect and verify that the current tone and Follow recover. Save notifications have their own check below.'
owner_check '#424 #443 #575 #590' 'Packaged startup and reconnect' "$podxt_read_switches" observe \
    'With USB connected, power on the rig and launch the owner USB build. Verify that the connection finishes without a false firmware warning. Quit, relaunch, then reconnect USB and check that both tabs recover.'
if [[ "$platform" == Linux || "$dry_run" == 1 ]]; then
    owner_check '#581' 'Linux USB permission settling' "$podxt_read_switches" observe \
        'On Linux, reconnect the PODxt Live USB cable. Confirm that the editor opens without a permission error or a manual Retry.'
else
    report 'skipped | #581 | Linux USB permission settling | Requires Linux.'
fi

report '[PODxt Live editing, audition and saves]'
owner_check '#391' 'Tap, EQ and direct controls' "$podxt_edit_switches DIRECT_EDIT_LOCKED" change \
    'Use an expendable working tone. Listen while checking Tap tempo, EQ, and the controls for two different models. Check that the displayed controls and heard changes agree, then reload the original tone.'
owner_check '#583' 'Select the already-playing tone' "$podxt_edit_switches AUTOMATIC_DRAFT_REPLAY_APPROVED" change \
    'From a clean PODxt editor, click the playing channel and listen for uninterrupted sound. Then choose a different saved channel and confirm it plays. Return to the starting channel.'
owner_check '#402 #573' 'Audition a Tone Locker file' "$podxt_edit_switches EDIT_BUFFER_SEND_APPROVED" change \
    'Use an expendable working tone. Audition a Tone Locker file and verify the tone, window behavior and return to the original. The Sync store has its own check below.'
owner_check '#390 #438 #447' 'Save a Tone on the PODxt Live' "$podxt_store_switches STORE_OWNER_APPROVED NOTIFICATION_READS_APPROVED DIRECT_EDIT_LOCKED" change \
    'Use a separately approved test slot with an original ready to restore. Edit the tone so the modified marker appears. Save the Tone on the PODxt Live. Confirm that the app refreshes its name after the save notification and clears the marker. Restore the original using the approved procedure.'
owner_check '#438' 'Save an FX setup on the PODxt Live' "$podxt_store_switches NOTIFICATION_READS_APPROVED SETUP_STORE_OWNER_APPROVED" change \
    'Use a separately approved FX setup slot and restoration procedure. Save the setup on the PODxt Live and confirm that the editor refreshes its name after the save notification. Restore the original setup.'
owner_check '#573' 'Sync a Tone Locker change and restore it' "$podxt_store_switches PODXT_REPLACEMENT_STORE_OWNER_APPROVED" change \
    'Use a separately approved test slot and keep its original ready to restore. Confirm Sync in the editor, verify the saved tone and restore the original using the approved procedure.'

report '[Shared desktop, files and logs]'
owner_check '#310 #587' 'Home and connection window' "$read_switches" observe \
    'Check the Connected and Supported cards and the Live and Offline buttons. Hide and reopen the connection window. Check that it still reports startup and reconnect progress.'
owner_check '#321 #433' 'Device Check and read cleanup stay responsive' "$read_switches G3_DEVICE_CHECK_READ_LOCKED" observe \
    'Start a consented read-only Device Check. Move the window during the read, then close or quit during a separate approved read. Verify that the window handles input and the connection releases.'
if [[ "$platform" == Linux || "$dry_run" == 1 ]]; then
    owner_check '#428' 'Hyprland workspace switch' '' offline \
        'On Hyprland, switch away from the editor and back. Verify that the window paints and accepts input. Skip on other desktops.'
else
    report 'skipped | #428 | Hyprland workspace switch | Requires Linux with Hyprland.'
fi
owner_check '#584' 'File dialogs keep the editor responsive' '' offline \
    'Use a disposable file. Leave the Save dialog open, then cancel and verify that the editor remains responsive and the file is unchanged.'
owner_check '#411 #455 #585' 'Shared header, status and compact PODxt layout' '' offline \
    'At wide and narrow window sizes, switch between the two editors. Check stable header and menu placement, the unsaved label, and the PODxt toolbar, status and tone line for an empty row.'
owner_check '#342 #411' 'Close and Quit prompts in offline tabs' '' offline \
    'Open disposable copies in both offline editors and make unsaved edits. Check Cancel on Close and Save As to fresh files on Quit. Verify the modified labels and which tabs close.'
owner_check '#342 #411' 'Close and Quit prompts in live tabs' "$read_switches DIRECT_EDIT_LOCKED VARIAX_LIVE_EDIT_SEND_LOCKED G6_EDIT_BUFFER_WRITE_LOCKED" change \
    'Use expendable working sounds. Check that a dirty live tab prompts on both Close and Quit. Cancel first, then use Save As to fresh local files when offered. Reload the original working sounds afterward.'
cli_check '#320 #387 #598' 'List local Workbench session logs' '' \
    'List local Workbench session logs in the terminal?' \
    diagnostics logs
owner_check '#320 #387 #598' 'Open, export and review a session log' '' offline \
    'Use Help → Help → Diagnostics… to open the log folder and export a fresh copy. Inspect the copy for action, connection and failure records from checks you actually ran. Verify normal idle time and bulk reads do not swamp the useful events. Skip if the session has no evidence for one of these observations.'
owner_check '#512' 'First backup offer for both families' "$read_switches G5_DEVICE_CHECK_BACKUP_LOCKED" observe \
    'Use a first-run session where the offer is available. Confirm one dialog lists both verified families. Proceed only if you agree to back up the selected families. Select backups to a fresh directory and check progress, per-family results, counts and folder. In a separate eligible session choose Skip and verify it is remembered. Keep existing backups and preferences intact. Skip if either starting state is unavailable.'

report 'Coverage limits | #320 #387 #598: The CLI lists local sessions and can export a completed log; desktop folder opening, active-log export and reviewing content are owner observations.'
report 'Coverage limits | #512: CLI startup-backup options do not reproduce the first-run dialog, progress or remembered Skip; GUI behavior remains tracked on #512.'
report 'skipped | #209 | Native package approval and startup | Final-release acceptance is outside this Linux/macOS owner USB run.'
report 'skipped | #98 #118 | In-app recording | Retired under #702.'
report 'Untested on hardware in this runner | Device families outside the Variax 600 and PODxt Live rig.'
exit "$failed"
