# PODxt Live cached recall evidence, owner card

Use PODxt Live firmware **3.01**. Run on **Linux ALSA first**, then on
**macOS direct USB**. Keep each platform's results separate. The probe
opens one checked attachment and holds the rig lock through checked
release and a final attachment check. It sends one identity request and
two pairs of read-only globals. All channel, control and save events
recorded by the probe are incoming observations.

## Prepare and capture

1. Work from the reviewed revision and record its full Git SHA, OS and
   architecture. Quit Workbench, Line 6 Edit and other MIDI clients.
   Connect one PODxt Live and leave its cable and power undisturbed.
2. On Linux use the existing PODxt Live ALSA route. Obtain the USB topology
   path from Device Check or the known attachment, and the current device
   address from `lsusb -d 0e41:4650`. Confirm the two describe the same
   attachment. The owner command takes both without guessing. On macOS the
   probe selects the single published PODxt Live and validates its USB path,
   address and registry generation. If the Mac still lacks published
   interfaces or the claim is busy or refused, keep the error as a blocked
   run. Use the existing passive-ready interface 0, alt 1 route. This
   procedure does not activate a USB configuration or seize the device.
3. Run from the repository root on the test computer. Keep the transcript
   locally in a new ignored backup directory for each run. The following
   Bash commands capture stdout and stderr and display the eight-second cue
   in the terminal. Replace the Linux example with the current coordinates.

   ```bash
   mkdir -p backups
   capture=$(mktemp -d backups/242-native-evidence.XXXXXXXX)
   set -o pipefail
   git rev-parse HEAD > "$capture/revision"
   cargo run --offline --manifest-path tools/variax-probe/Cargo.toml \
     --bin podxt-recall-evidence -- --owner-run 8-2.1 11 2>&1 | tee "$capture/probe.log"
   ```

   On macOS use the same commands with only `--owner-run` after `--`.
   Let each run finish so the transcript includes the checked release and
   attachment result. Do not unplug or terminate it during the timed run.

## Evidence order on each platform

| Run | Owner action and independent reference | Evidence to compare |
| --- | --- | --- |
| 1. Clean control | Start with an already-known clean playing channel. Record the POD display channel immediately before and after. Leave the controls untouched. | Both global 17 samples agree with the displayed channel. Use the zero-based index, e.g. 2A = 4. Both global 28 samples are expected to be 0. |
| 2. Existing edit | If a known unsaved physical edit is already present, record the channel and how the edit was established. Leave it in place and keep the controls untouched. Otherwise mark this row pending. | Both 17 samples agree with the display. Record both raw 28 values and compare with the clean control. A missing reply is distinct from a 0. |
| 3. Controlled transitions | Pending exact owner approval. Define the approved channels or control, starting state, single action, and restoration before testing. A separate capture for each transition can use the cue to bound that action. | Compare global 17 with the independent display before and after an approved physical recall. Compare global 28 and notice order for approved physical edit or return to the original value. Evaluate app-initiated edits separately under their own procedure. |

Record the conditions and independent display readings with each local
log. Compare the two routes only after each route has its own clean
control. Record any transition that happened during a query window, and
keep it distinct from a stable comparison. The two globals are separate
queries. They do not form an atomic sample.

The receiver drains for 200 ms, sends one identity request with a
2-second reply window, reads 17 then 28 with 300 ms per query, listens
without sending for 8 seconds, then reads 17 and 28 again with the same
budgets. It stays in each reply window to detect extra replies. Records
carry monotonic time since the link opened and preserve event order even
when replies share a chunk with notices. The raw frames are displayed in
hex. Record incomplete output as such if a reply is missing, late, malformed,
unexpected or ambiguous, if framing fails, or if the checked release
or attachment check fails. No retry follows a failed exchange.

A save notification with a decoded bank and slot is positive evidence
for that observation interval. Silence gives no evidence about saved
slot freshness. No deliberate save, Program Change, upload, or replay
is part of these runs. Testing an addressed save across a receiver
handoff requires a separately approved exact procedure and independent
evidence of the stored slot. Native cache admission remains closed.

## Smallest production patch to evaluate after the probes

- **Linux first.** Keep the existing exact-generation ALSA raw MIDI
  descriptor and MIDI assembler through a covered bank read and foreground
  recall. Move save classification to the common receive boundary, before
  the request-specific reply filter. Let passive discovery and the active
  operations borrow that receiver in order under the rig lock. A yield
  that requires descriptor release, including a Variax operation, ends
  coverage unless the new consumer can prove ordered catch-up for the same
  attachment. Start fresh addressed proof when continuity is unavailable.
  Preserve checked close and fail closed on close failure or replacement.
  The current discovery listener, bank reader and scoped recall adapter
  own separate receive paths, so adding a poll to recall alone cannot
  cover the gap.
- **macOS second.** Apply the same ordering at the driverless interface 0,
  alt 1 receive dispatcher (IN endpoint `0x84`, OUT `0x03`). Route notices
  before reply handling during Follow, bank reads and recall. Keep the
  registry generation, topology path and address bound to the shared
  claim. Treat a pause that releases the claim or stops reception as a
  gap unless exact catch-up is proved. Interface 1 belongs to the Variax
  route. Preserve the existing non-seizing opener and checked interface
  release.
- **Later evidence.** Using an exact approved procedure, independently
  establish when and where a saved slot changed. Test a notice before,
  during and after each receiver handoff, including a missed notice,
  receive failure, replacement, and failed release. Compare its ordering
  against addressed bank proof and the recall request. The standalone
  probe spans one claim only. It observes global replies and ingress on
  that claim and does not establish coverage through the app's handoffs.
