# Test card — Phase 2, Stage 1: USB recognition (G1)

> The mode selector below describes the historical builds in this record.
> Current [Device check](../guides/device-check.md) opens directly on **This computer**.

Issue [#158](https://github.com/guirossibrum/VariaxWorkbench/issues/158); results
go to [#125](https://github.com/guirossibrum/VariaxWorkbench/issues/125).

> **Use this card only with the build from `master` after #158 has merged.**
> Earlier builds keep G1 locked and offer Simulation only.

G1 is open in that build by your direct permission of 2026-11-22
([G1 ledger, section 5](../hardware-gates/g1.md#5-g1-authorization-record)).
Only step 1 can run on real hardware. It reads what Linux already knows about
connected USB devices and sound cards and sends nothing to the PODxt Live or
the guitar. Steps 2–4 (gates G2–G3) stay locked. **This computer (G1)** is
shown only on Linux. Closing the window in the same moment as Yes cancels,
and nothing is read.

## Already checked, without the guitar

These counts are from the unfinished #158 working tree. They used pretend
devices and temporary fake trees. They are not the real step, and they did
not read this computer's `/sys` or `/proc`.

- `cargo test --all-features`: **458** (339 library, 93 window, 26 integration).
- `cargo test --no-default-features --features gui`: **457** (338 library, 93 window, 26 integration).
- `cargo test --locked --no-default-features --features portable-math`: **364** (338 library, 26 integration). The window is not part of this check.
- Clippy, with warnings denied, passed for those three setups and for the Windows portable-math target. That Windows check does not build the window, so hiding **This computer (G1)** outside Linux was read from the code only.

## You need

- PODxt Live with the Variax 600 attached by its VDI cable, powered on.
- The USB cable.
- This checkout at the `master` commit that contains #158.

## Steps

1. Leave the USB cable unplugged. In the project folder, update to `master`
   and start the app:

   ```sh
   cargo run --release -- --display x11
   ```

   (or the launcher Claude prepares for you).
2. Click **Device check…**. Check:
   - the orange banner says *Only gate G1 (USB recognition) is open in this
     build*;
   - **Mode** shows **Simulation** selected;
   - step 1 says *real device: open* and steps 2–4 say *real device: locked*.

   If any of these differ, stop and report.
3. Close the app. Plug the PODxt Live into USB. Wait 10 seconds. Note anything
   the PODxt Live shows now: this is Linux's own start-up, before the app runs
   ([g1.md section 3b](../hardware-gates/g1.md#3b-kernel-startup-traffic-not-caused-by-the-app)).
4. Start the app again and click **Device check…**.
5. Under **Mode**, choose **This computer (G1)**. Steps 2–4 must now say
   *locked in this build* and step 1 *waiting for your answer*. Nothing has
   been read yet.
6. Read step 1's *What it does* and *Risk*. Click
   **Yes, read this computer's USB list**. (Pressing Enter instead answers No.)
7. Step 1 finishes. The window says *Step 1 finished. Steps 2–4 stay locked in
   this build*, and no Yes/No buttons are shown any more.
8. Click **Copy detailed report (#125)** (or open **Reports** and copy the
   detailed report). That is the schema 1 text for this issue. The steps 1–2
   report is a different, shorter text. Close the app.

## Expected display

- Step 1 *passed*, with a line like
  `PODxt Live 0e41:4650 found at USB 1-2; interface 0 driver snd-usb-pod,
  interface 1 driver snd-usb-variax; sound cards: 0 "PODxt Live"`.
  The bus path (`1-2`) and card numbers depend on your computer.
- The sound-card list should include **PODxt Live** if the POD answered
  Linux's start-up request. A separate Variax card is expected to be
  **missing**: the stock Variax driver does not accept this guitar's identity
  (a source reading, not yet observed).
- If interface 1 shows `driver none` or the PODxt Live is not found, that is a
  result to report, not a failure of the test.
- Nothing changes on the PODxt Live display, lights or sound when you click Yes.

## Paste into #125

1. The Report text. It starts with
   `device-check schema=1 mode=this-computer gates-open=G1 writes=none` and
   lists, for step 1: gate G1, your Yes/No, passed/stopped, the USB
   vendor/product, the bus path, interface numbers and driver names, and the
   sound-card list. It contains no serial number, file path or preset name.
2. The `master` commit you ran (`git rev-parse --short HEAD`).
3. One line on what the PODxt Live showed at plug-in (step 3).
4. One line saying whether anything changed when you clicked Yes.

If you stopped early, say at which step and what you saw.

## Stop at once if

- the app offers to run step 2, 3 or 4 in **This computer (G1)** mode;
- it asks for a password or permissions;
- it lists more than one PODxt Live;
- it shows an error;
- the PODxt Live changes in any way when you click Yes.

Unplugging the USB cable is always allowed.
