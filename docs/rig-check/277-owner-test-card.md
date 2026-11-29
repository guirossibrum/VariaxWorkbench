# Rig Check owner test card for #277

Use an owner-approved macOS USB build that contains the #277 comparison fix
(`0dc1597`). Connect the Variax 600 (3.10) to the PODxt Live (3.01) by VDI.
Start each test in **Real rig** mode and accept the start notice. Close
other editors and keep the PODxt controls and channel fixed. [Issue #277](https://github.com/guirossibrum/VariaxWorkbench/issues/277)

In each run, choose **Run** for 0.1 (computer), 0.2 (USB), 1.1 (see PODxt),
2.1 (PODxt identity), 1.2 (interface release), 3.1 (Variax identity) and 3.3
(full current program). Choose **Skip** for other cards unless named below.
Use **Stop** on the specified result, then **Run** on the final guard (6.2).
Leave every live-edit and save card unrun. The only allowed upload is 6.2's
existing restoration of the captured working buffer in the second test.

## 1. Checksum before and after moving the tone knob

1. Before starting, put the Variax volume fully up and tone fully down. Keep
   the same preset selected throughout. Hold both knobs still through 3.3.
2. Skip 3.4 and the remaining cards up to 7.2 (Variax knob sweep). Choose
   **Start**, press **OK** on **Get ready**, then wait for the cue. Turn
   volume fully down and back up. Sweep tone to the other stop and leave
   it fully up for the guard.
3. On the 7.2 result choose **Stop**, then run 6.2 with both knobs still.
   The guard samples the held position before any return action. The report
   covers the two held positions and the controller traffic between them.

## 2. Restore an unsaved Variax starting edit

1. Start with a known, disposable edit already playing in the guitar's
   working buffer, such as a deliberate output-trim change made via a
   separately approved workflow. Keep its original preset selected and
   record the slot and intended edit. A tone-knob move alone is insufficient.
   If a prepared edit is unavailable, leave this test pending. Hold the
   knobs still throughout.
2. After 3.3 reports **checksum OK**, run 3.4 (back up all 60 presets).
   Let the sweep finish. Press **OK** at each **Get ready** prompt and wait
   for the cue. Move the physical selector one position away at the first
   cue and back at the second. Keep the bank knob fixed. Expect **Back on
   the saved …** and the notice that 6.2 will restore the captured edits. The saved sound is now playing.
3. On the 3.4 result choose **Stop**, then run 6.2. Expect **the Variax
   starting working buffer was restored with your unsaved edits**.
   Leave the selector in place through USB release.

## Evidence to retain

Keep both original reports and their companion `*-evidence/` directories
from the run location (default on Mac is **Documents/Rig Check**). Real runs
save evidence automatically. Record the starting slot, edited field and
knob positions with the reports. Use **Show technical details** to inspect
results. The written report includes the technical lines and hex messages.
The JSON lists the step `outcome`, `results`, `technical` and `checksums`.
The raw message bytes are in the text section of the same report.

| Check | Required report evidence |
| --- | --- |
| Both runs | Real mode, app commit, tested identities at 2.1 and 3.1, and 3.3 showing 35 of 35 chunks, 1,092 words, checksum OK, program SHA-256, checksum word and `variax-start/program.bin` with its reply files. 6.2 passes and reports USB release. Steps 4.x and 5.x are unreached. |
| Movement | 7.2 reports tone CC 79 range 0–127. At 6.2, **Variax starting program: live tone position and dependent checksum** is INFO, with a nonzero tone-position difference (words 871/872 within masks `0x00FFFF`/`0xFF0000`) and a changed word 1091. Each line records expected, actual, XOR and bit count. The INFO classification requires the original and sampled checksums to validate. The 6.2 messages contain the full read. There is no upload or store. |
| Restoration | 3.4 passes, identifies the physical starting slot, records a REPORT for its **starting buffer (unsaved changes)** with the intended non-position difference and per-word details, and confirms return to the saved slot. The 3.4 library manifest and files provide that slot's saved bytes. At 6.2 the explicit **restored with your unsaved edits** result proves the full read-back matched the 3.3 capture. The 6.2 messages show the existing working-buffer upload (`0x43`) followed by a full read (`0x3C`), with no store command (`0x61`). |

Stop on an unverified device, failed read, checksum error, selector mismatch,
missing evidence, or USB cleanup error. If a prerequisite fails, choose
**Stop** and skip the final guard. The Mac runner handles USB release when
the guard is skipped. Keep the original failure and any partial evidence.
For the movement test, require the 0–127 sweep, a changed position, and a
changed checksum word. For restoration, a return to a
matching preset alone leaves the result inconclusive. A failed guard ends
the procedure. Keep its report and leave the rig alone for review.

The offline fixtures in
[variax_position.rs](../../src/rig_check/testing/variax_position.rs)
exercise the two shortened runs and the final guard's stale-checksum STOP.
