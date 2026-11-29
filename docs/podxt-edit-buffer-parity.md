# PODxt Live edit-buffer parity for #393

This is a static comparison of Line 6 Edit 3.06 with Workbench at
`9ac56c51`. It covers the Editor and Transfer menu commands in P06,
and the connected Swap Buffer actions in S04. The original request and
send shapes can be compared against the existing synthetic transfer
transcript. Local tone behavior and device traffic below are separate
from owner-run verification.

## Original behavior

`L6EditorApp.AppMenuBar` exposes Get and Send in its Editor and Transfer
menus. The three Swap Buffer commands are visible in the Editor menu.
`L6EditorApp.UpdateCommandsEnabled` gates Get and Send on an idle,
connected editor. Merge has no menu item. `L6SharcToneEditor.OnTapTempo`,
`OnFXSetup` and `OnParamChange` invoke it from visible workflows.
Randomize and Mutate have handlers, but their menu flag is disabled in
the shipped build. They are post-1.0 work under #396.


| Action | Order, fields and synchronization | Successful action traffic on an established link |
| --- | --- | --- |
| Get Edit Buffer | `L6EditorApp.OnAction` requests the live tone first. `L6Editor.SetCurrentPatch` calls `L6SharcToneEditor.OnSetCurrentPatch` for model checks, then `L6Editor.AskSave`. A dirty file or manual tone offers Yes, No and Cancel. Yes must save successfully. A dirty device-library entry in normal device edit mode does not trigger this file/manual prompt. On acceptance, the reply's name and models become a clean manual tone with no file or device-library location. The local bank's sync flags stay as they were. On Cancel or failed Save, the outgoing tone stays selected. Both branches send before the editor paints the result. | `03 75` → `03 74 0A` reply → one `03 74 0A` send of the accepted tone or the outgoing tone. A failed request stops before AskSave. |
| Send Edit Buffer | `L6EditorApp.OnAction` sends the current editor tone through `L6PatchManager.SendEditBuffer`. Selection, dirty state and slot sync flags stay as they were. | One `03 74 0A` send, with no patch read-back. |
| Merge Edit Buffer | `L6Editor.MergeEditBuffer` requires an idle connected device and can defer to the UI thread. `L6PatchManager.MergeEditBuffer` reads the working tone and calls `SetCurrentPatchData`. `L6Patch.CopyModelDataFrom` replaces all models, including routing, block flags, tempo and linked Variax settings. It preserves the destination name, tags, type, target identity and editor selection. The patch becomes dirty and any associated librarian slot becomes unsynchronized, even for equal model data. The controls refresh without AskSave. | `03 75` → `03 74 0A` reply. |
| Copy current to Swap Buffer | `L6Editor.CopyCurrentPatchToSwapPatch` takes a local copy with name, metadata, models and target information. The current tone and sync flags stay as they were. | None. |
| Paste Swap Buffer to current | `L6Editor.CopySwapPatchToCurrentPatch` applies only the captured models via `L6PatchManager.SetCurrentPatchData`, preserving the destination name, tags and location. It marks the patch dirty and a selected librarian slot unsynchronized before sending, then updates controls and metadata. An empty Swap Buffer leaves the tone unchanged. No AskSave. | One `03 74 0A` send if connected and the buffer contains a tone. |
| Exchange current with Swap Buffer | `L6Editor.SwapCurrentPatch` copies the outgoing tone first, applies the old Swap Buffer as above if populated, then saves the outgoing copy as the new Swap Buffer. An empty Swap Buffer makes this a local capture. The outgoing copy is retained even when the transport reports an error applying the incoming models. No AskSave. | One `03 74 0A` send for an exchange with a populated buffer on a connected editor. |

`L6SharcTonePatchManager.RequestPatch` waits one second for a reply and
sends again after a timeout, up to three sends. The edit-buffer branch
starts with the block-end requirement satisfied. Its successful read uses
one request. `L6SharcToneMIDITranscoder.DecodePatch` constructs a new
patch from the 16-byte name and model data. `EncodePatch` rebuilds
the payload from the current patch's name and models. It initializes
unused bytes, normalizes switch values, and sets the physical volume
pedal level to full. An original resend need not be byte-identical to
the received dump. File-only tags have no wire field. No action in the
table sends a Program Change, addressed store (`03 71`), or store
completion (`03 72`). Merge and Swap can change the librarian's local
entry and sync indicator. The saved tone in the device remains separate.

The original also has a manager-level `L6PatchManager.GetEditBuffer`
used outside the menu flow. It directly sets the current patch from
the reply. The menu instead calls `RequestEditBuffer` and then routes
through the editor's selection and AskSave flow. Merge is triggered,
for example, by `L6SharcToneEditor.OnFXSetup` and `OnTapTempo`.
Notification timing and dispatch are tracked in #390 and #391.

## Workbench before #393

| Path | Current behavior |
| --- | --- |
| Editor Get | `LivePanel::refresh_current` → `get_editor_buffer_tracking_reply` checks the attachment and reads the playing channel (`03 57 11`), the working tone (`03 75`), packs (`03 0E`), then the playing channel again. It keeps the addressed editor/session model, rather than making an untitled manual tone through AskSave. Unanswered reads use Workbench's late-reply isolation. |
| Whole-tone resend | `send_whole_tone` checks identity, expected channel, working tone and pack eligibility. It then requires a matching addressed saved slot in a verified backup, rechecks the channel, sends `03 74 0A`, and verifies the playing buffer and channel afterward. This is the separately gated #222 procedure. |
| Session draft replay | Uses the whole-tone procedure and requires its separate replay approval. Replay is separate from the user-triggered original Swap Buffer commands. |
| File Swap Buffer | `PodxtToneHistory::swap` captures or exchanges model data locally, retaining the current tone's name and tags. There is one combined command, an equal-settings no-op, and local undo. There are no distinct connected Copy, Paste and Exchange actions. |

## Workbench editor action

The owner kept the #222 checks on the separate verified test procedure.
The desktop File actions → Edit Buffer menu and
`device edit-session podxt` use the original successful traffic in the
table. Workbench establishes matching attachment identity, frames replies,
isolates late data after read timeouts, and checks transport release.
Editor Get can reopen the same attachment after AskSave when the prompt
outlives the read lease. Get uses cached model packs, when available,
for the original substitutions and warning without sending a pack query.
Merge retains a separate local librarian draft
and does not replace the saved-slot image. The send switch for #393
remains closed for Get, Send and applying Swap. The #222 and replay
switches keep their separate approval.

The [terminal command and choice mapping](cli-coverage.md#podxt-editor-edit-buffer-393)
covers the five menu commands and the event paths that trigger Merge. Offline fixtures distinguish a saved slot
from the working tone, verify the original frame and successful request
counts, preserve destination metadata in both Swap directions, and
check the closed switch before discovery. Native rig acceptance remains
pending.
