# Rig Check wizard design

The wizard and terminal share a background runner. Each card describes the action, evidence, risk, gate and prerequisites, and waits for Run or Start. **SEE** and **HEAR** use 34 logical points. Progress shows visit order and catalogue ID. Display differences lead the summary. Raw bytes and hashes stay in the saved report.

Real mode shows the start, save and unverified Variax evidence notices. Saves require all applicable earlier checks to pass and exact typed confirmation. Failure makes the rest of the run read-only. See the [generated switch state](../switch-state.md) for path availability.

Reports, run state and evidence for each Rig Check run are kept together
under `Documents/Rig Check/report/`. The launch screen can read earlier
reports in their original locations. A continuation saves into the new
report folder. Session logs use `Documents/Rig Check/log/rig-check/`.

## Screen index

Mockups use generated Practice data and render offline. See [Owner review gaps](#owner-review-gaps).

| Screen | File |
| --- | --- |
| Choose Practice or Real rig | [01-choose-mode.png](mockups/01-choose-mode.png) |
| Start risk notice: Quit / Accept and continue | [02-start-notice.png](mockups/02-start-notice.png) |
| Step card, read step: What it does / What you'll see and hear / Risk | [03-step-card-read.png](mockups/03-step-card-read.png) |
| Step card, live step (real rig) | [04-step-card-live.png](mockups/04-step-card-live.png) |
| Running, with the current read, progress bar, elapsed time and Stop | [05-running.png](mockups/05-running.png) |
| Get-ready countdown before a physical action | [06-listening.png](mockups/06-listening.png) |
| Didn't see it: Skip / Try again | [07-not-seen.png](mockups/07-not-seen.png) |
| Listening question: Yes / No / Not sure and a note, with what the byte checks proved | [08-listening-question.png](mockups/08-listening-question.png) |
| Save notice naming the slot and the backup; Save stays disabled until the confirmation is typed exactly | [09-save-notice.png](mockups/09-save-notice.png) |
| Summary with rig state, results preview and Save report | [10-summary-preview.png](mockups/10-summary-preview.png) |
| Step result with the channel name, a display check, Continue and Stop | [11-step-result.png](mockups/11-step-result.png) |
| Reviewing an earlier result | [12-review-result.png](mockups/12-review-result.png) |
| Reviewing the accepted start notice | [13-review-start.png](mockups/13-review-start.png) |
| Recording a display mismatch | [14-display-difference.png](mockups/14-display-difference.png) |

## Laptop and Retina views

The screen index above uses 1180×800 logical points at 1×. These Practice
examples use the same narrower 1120×760 logical viewport at both scales.
The Retina PNGs are rendered at 2 pixels per point (2240×1520 pixels).

| Practice screen | Run heading | Catalogue reference | Laptop 1× | Retina 2× |
| --- | --- | --- | --- | --- |
| VDI disconnect and reconnect card | Step 16 of 35 | Catalogue ID 6.1 | [Laptop](mockups/laptop-vdi-card.png) | [Retina](mockups/retina-vdi-card.png) |
| VDI Get ready before unplugging | Step 16 of 35 | Catalogue ID 6.1 | [Laptop](mockups/laptop-vdi-get-ready.png) | [Retina](mockups/retina-vdi-get-ready.png) |
| PODxt expression-pedal sweep | Step 21 of 35 | Catalogue ID 7.4 | [Laptop](mockups/laptop-expression-pedal.png) | [Retina](mockups/retina-expression-pedal.png) |
| PODxt channel recall and return | Step 29 of 35 | Catalogue ID 4.7 | [Laptop](mockups/laptop-podxt-channel-recall.png) | [Retina](mockups/retina-podxt-channel-recall.png) |
| USB devices and drivers | Step 2 of 37 | Catalogue ID 0.2 | [Card](mockups/laptop-usb-inventory-card.png) · [Result](mockups/laptop-usb-inventory-result.png) | [Card](mockups/retina-usb-inventory-card.png) · [Result](mockups/retina-usb-inventory-result.png) |
| Open and give back the guitar interface | Step 6 of 36 | Catalogue ID 1.2 | [Card](mockups/laptop-guitar-interface-card.png) · [Result](mockups/laptop-guitar-interface-result.png) | [Card](mockups/retina-guitar-interface-card.png) · [Result](mockups/retina-guitar-interface-result.png) |
| Rig back to its starting state and connections released | Step 35 of 35 | Catalogue ID 6.2 | [Card](mockups/laptop-rig-guard-card.png) · [Result](mockups/laptop-rig-guard-result.png) | [Card](mockups/retina-rig-guard-card.png) · [Result](mockups/retina-rig-guard-result.png) |

The total drops after the expected firmware skips for PODxt Live 3.01 (2.7)
and Variax 3.10 (3.7). The 0.2 example precedes both decisions, 1.2 follows
2.7, and 6.2 follows both. In those paired examples, cards focus Skip and
results focus Continue. At both scales the main panels fit, and 6.2 needs
sidebar scrolling.

## Blocked continuation at laptop and Retina scales

The synthetic 2.2 starting-tone recheck blocks 3.3. Both channels are 5B. Byte 159 (linked Variax model, CC 120) shows expected `0x14` and actual `0x15`.

| USB cleanup | Laptop 1× | Retina 2× | Actions |
| --- | --- | --- | --- |
| Release verified | [Laptop](mockups/laptop-resume-blocked.png) | [Retina](mockups/retina-resume-blocked.png) | **Open source report** has focus and returns to the source report. **Start fresh** starts a new run without the continuation plan. |
| Release failed | [Laptop](mockups/laptop-resume-cleanup-failed.png) | [Retina](mockups/retina-resume-cleanup-failed.png) | **Open report** has focus and opens the attempt report inline. The screen asks for a manual rig and USB check. |

Both screens label the attempt path **Working report**. **Start fresh** requires verified USB release.

## Prompt text the wizard uses

The current 7.1–7.5 flow is **Start** → **Prepare** → **Get ready** → **NOW**.
The step card shows what to do. Prepare says “Press OK when you're ready.
A short countdown tells you when to start.” Get ready counts down from
10 seconds and offers **+10 seconds**. NOW shows the action for a
60-second window. A match during the countdown can complete a 7.1–7.5 phase.
Continue checks evidence so far. **Try again** restarts with the existing
checks. During device reads, keep controls still. Playing is fine.

Step 6.1 opens its listening window after the countdown and shows the
phase's cable cue. The unplug cue says “Unplug the VDI cable from the
guitar. Leave the PODxt Live USB cable connected.” The reconnect cue says
“Plug the VDI cable back into the guitar.” Identity fallback can run between
windows with the cue cleared. Reconnect requires the starting identity.

### Window keys

| Screen | Focus | Enter or Space | Other keys |
| --- | --- | --- | --- |
| Choose mode | Practice | Practice | The other button is Real rig, This Mac, or This computer, depending on the build |
| Start notice | Quit | Quit | Accept and continue is the other button |
| Step card | Skip (S) | Skip | R starts or runs, S skips, Q stops. Backspace reviews when a prior result exists. Back is a button. |
| Save notice | Skip | Skip | Save stays disabled until the confirmation matches |
| Prepare | OK | OK, which starts the countdown | Skip and Stop are buttons |
| Get ready and NOW | The screen does not move focus | A click on Continue ends the wait during the countdown and during NOW. Tab can reach that button. | +10 seconds during Get ready. Stop asks the step to finish. |
| Didn't see it | Skip | Skip | Try again and Stop are buttons |
| Listen | Not sure | Not sure | Yes and No are buttons |
| Current result | Continue | Continue | Different…, Repeat this step when `can_repeat`, Stop, Back. Backspace reviews. |
| Review | Return to current step | Return | C returns. Back and Backspace move only through recorded screens. |

Closing the window on a card skips. Closing it on Prepare or Didn’t see it stops.

### Terminal keys

| Screen | Enter | Other input |
| --- | --- | --- |
| Start | Quits | `accept` or `a` starts |
| Step card | Skip | `[r]` starts or runs, `[s]` skips, `[q]` stops, `[b]` reviews. Any other line also skips. |
| Prepare | OK | `[s]` skips. `[q]`, Stop, or a closed input stops. Any other line skips. |
| Countdown | Continue, which ends the wait | `[+10]` adds ten seconds. `[q]` stops. The line already names what is being watched. |
| Didn't see it | Skip | `[t]` tries again. `[q]` or a closed input stops. |
| Listen | Not sure | `[y]`, `[n]`, `[?]` |
| Current result | Continue | `[b]` reviews, `[c]` continues, `[d]` records a display difference when offered, `[r]` repeats when `can_repeat`, `[q]` stops. |

| Prompt | 7.3 channel change | 7.4 pedal sweep |
| --- | --- | --- |
| Card title | Switch the PODxt Live to a named channel | Move the PODxt Live pedal |
| You do | Press the footswitch for the named channel, then switch back. | Rock the pedal from heel to toe and back, then leave it where it was. |
| Act sentence, each phase | "On the PODxt Live, press the footswitch for channel {label}." then "press the footswitch for channel {label} again." | "Rock the PODxt Live pedal from heel to toe and back, then leave it where it was." |
| Watched event | channel change to {label}, then channel change back | pedal sweep (CC 7 or CC 4) |
| Live label for CC 4 and CC 7 | "pedal", on every PODxt listen, including 7.3 | "pedal" |

**Proposed for #248.** For 7.1–7.5, Prepare would name the control and where
to stand. Get ready would say “Do not act yet. The instruction appears at
zero.” The action and Continue would appear at NOW. The one listening
window would accept only fresh motion. 7.1 and 7.3 would keep their existing
preflight before Prepare and 7.5 would remain receive-only. Step 6.1 would
keep its cable countdown and identity order.

The proposed 7.3 cue names the **channel footswitch** and asks the player to
leave the expression pedal still. The trip out and back each have a prepare
and countdown. The proposed 7.4 cue names the **expression pedal** and asks
the player to leave the channel footswitches alone. Seen lines would label
CC 4 and CC 7 as “expression pedal”.

For #297 continuations, the proposed preview and progress copy distinguishes
**Resume retries** (for example, 3.3 after a checksum mismatch), **Read
again first** (3.2), and **Expected skip, kept** (2.7 and 3.7). User skips
can need attention. Reused passes keep **REUSED**. The existing Resume
confirmation and read-only starting-state revalidation govern admission.

## Recover an accidental Skip

Back reviews recorded results without device traffic. Choose **Run skipped check** → **Open check card** → **Run** or **Start**. Return, **Keep it skipped** and **Skip** are the default focus on the respective screens. Escape cancels confirmation. The terminal uses **run skipped**, **[o]** and **[r]**, with Enter keeping the skip at confirmation and on the card. Continue returns to the pending prompt. [Owner decision #276](https://github.com/guirossibrum/VariaxWorkbench/issues/276#issuecomment-7198373640).

Recovery requires a stable prompt in the same run and an explicit card Skip before the check started. The offer uses recorded state. Run revalidates attachment, firmware, starting state, gates and prerequisites under run ownership using the existing preflight. A live check must still be safe in original order. Past sends, in-action or automatic skips, stores, the final rig guard and uncertain outcomes are ineligible. Failures and unresolved cleanup or stores retain their safety restrictions. A refusal shows the first reason and preserves the skip.

| Check | Evidence required at explicit Run |
| --- | --- |
| Computer, inventory, engine, offline compatibility and audio inventory (0.1–0.3, 2.7, 8.1) | Ordinary catalogue prerequisites and build availability. |
| Find the PODxt Live and first identity (1.1, 2.1) | Same unique USB attachment as 0.2. Step 2.1 obtains its identity through the ordinary route. |
| Interface release, current tone, addressed channel, Variax identity and PODxt pedal (1.2, 2.2, 2.3, 3.1, 7.4) | Verified attachment and current PODxt Live identity. A recovered 2.3 also compares with the existing 2.5 backup when present. |
| PODxt backup and editor Get (2.5, 2.6) | Verified attachment and PODxt identity, plus the 2.2 channel and tone. |
| Variax settings, current program and knobs (3.2, 3.3, 7.2) | Verified attachment, PODxt relay, and Variax identity. |
| PODxt tuner (4.8) | Original device order, verified attachment and PODxt identity, 2.2 channel and tone, and tuner verified off. |

Snapshot reads require the starting state to be unused by later device
checks. Out-of-order operations that need fresh position or restore
evidence stay unavailable. The runner checkpoints before execution, keeps
the original skip and any new attempt under the same catalogue ID, and
reevaluates downstream Needs and save admission. Earlier blocked visits
remain in history. A preflight refusal records zero executions. Failed
executions keep their outcome and impose the ordinary failure policy.

| Screen | Mockup |
| --- | --- |
| Review a user-skipped check with Return focused | [15-review-skipped.png](mockups/15-review-skipped.png) |
| Confirm the recovery with Keep it skipped focused | [16-confirm-skipped.png](mockups/16-confirm-skipped.png) |
| Review a skipped check whose prerequisites changed | [17-skipped-unavailable.png](mockups/17-skipped-unavailable.png) |
| Return to the same pending backup card after the read | [18-return-after-skipped.png](mockups/18-return-after-skipped.png) |
| Recovery result with the original Skip recorded | [19-recovered-result.png](mockups/19-recovered-result.png) |

Offline Practice and headless checks cover unchanged navigation traffic,
safe defaults, explicit recovery, checkpoint and attachment refusals, save
admission and correlated reports. Hardware verification is pending.

## Owner review gaps

Owner design approval is pending for [#248](https://github.com/guirossibrum/VariaxWorkbench/issues/248).
Mark each row **Approve** or **Change** and keep native screenshots private.
The mockups provide headless evidence. Native focus, live countdowns and
connection transitions still need review.

| # | Criterion | Owner review | Mark |
| --- | --- | --- | --- |
| 1 | Choose a mode | Review the Practice focus default and native platform copy. |  |
| 2 | Start notice and safe default | Check the native focus ring on Quit. |  |
| 3 | Each step waits for its own confirmation | Confirm the flow with the keyboard in Practice. |  |
| 4 | Step card explains the action and risk | Review readability and the Records line. |  |
| 5 | Large SEE and HEAR | Check readability from playing position. |  |
| 6 | Running status | Review a moving progress count if needed. |  |
| 7 | Get ready and physical action | Review OK as the focus default and the countdown-to-action sequence. |  |
| 8 | Retry after a missed action | Check the native focus ring. |  |
| 9 | Listening question | Review the prompt and focus ring. |  |
| 10 | Separate save notice | Check the Skip focus ring plus disabled and enabled Save states. |  |
| 11 | Step outcome and display check | Review the focused Continue and the mismatch flow. |  |
| 12 | Progress and stable references | Review progress-list placement and the run heading alongside the report IDs. |  |
| 13 | Summary and report | Review a completed Practice summary and whether to offer Open folder. |  |
| 14 | Back and Return | Review focus and wording in native Practice. |  |
| 15 | Narrow laptop view | Review the native layout and whether the sidebar should follow the active step. |  |
| 16 | Retina view | Review native scaling and focus on a Retina display. |  |
| 17 | Screenshots of wizard states | Keep native screenshots privately, including focus states. |  |
| 18 | Blocked continuation | Review the mismatch, cleanup instructions, focus and report destinations. |  |

Review the Mac and Windows mode copy and the VDI reconnect and identity
screens. The earlier 01, 02, 07 and 08 renders have focus disarmed.
Review focus in native Practice. Open choices include progress placement,
the Records line, Practice and Get ready defaults, and Open folder.

The [original prompt proposal](https://github.com/guirossibrum/VariaxWorkbench/blob/235dfc56766db72c6bad5dfd147446fdc6917b01/docs/design/rig-check-guided-prompts.md)
records candidate wording and the owner-run evidence. The [mockup reproduction and checklist evidence](https://github.com/guirossibrum/VariaxWorkbench/blob/235dfc56766db72c6bad5dfd147446fdc6917b01/docs/design/rig-check-wizard-review.md)
records the render commands, revisions and checksum.
