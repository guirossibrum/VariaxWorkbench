# PODxt Live automatic draft replay test card

Use a TRACE-enabled USB build with automatic draft replay enabled and a
verified PODxt Live attachment. Record the build, route, firmware, installed packs, and the names
of the slots under test. Close other device tools and turn off Variax linking
for the selected tones. Before testing, confirm the G6 prerequisites, including
the #6/#22 coefficient-parity decision and the approved procedure for restoring
the playing tone. Keep a complete, manifest-verified Device Check backup with
all 299 entries as the baseline.

1. Choose two saved tone slots A and B, for example 1B and 1C. Start in Live
   on A. With a stomp model that has a Drive control, change Drive to 37%,
   then to 20%. A should show `!` in the channel list. Leave B clean.
2. Select B in the editor. It should play its saved tone after one outgoing
   Program Change. A should still show `!` while B plays. Select A in the
   editor. It should show Drive at 20% and play that edited tone after one
   outgoing `03 74` working-buffer frame. A should still show `!`.
3. While A's edited tone is playing, use the PODxt footswitches to select B,
   then A. The incoming Program Change into B should show B's saved tone
   without an outgoing selection message. The incoming Program Change into A
   should cause one outgoing `03 74` with A's latest edited tone. Check that
   A again plays with Drive at 20% and shows `!`.
4. Use the session log to count outgoing messages for each selection. The
   edited-slot sends should have zero outgoing Program Changes, stored-slot
   requests, or playing-buffer read-back requests. If a raw trace is available,
   compare the 160 payload bytes in the two outgoing `03 74` frames. They
   should match when no intervening edit was made.
5. Edit a third slot C, leaving B clean. Request to close the app. Verify
   that the warning lists A and C by slot and tone name. Choose
   **Keep editing** and verify that each listed slot still shows `!` in
   the channel list, including slots that are no longer playing.
6. Run a separate read-only Device Check library backup into a new folder,
   verify its manifest, and compare all touched saved slots byte for byte
   against the baseline. Close the PODxt tab and discard the test edits.
   Use the approved procedure to restore the saved playing tone and record
   the final slot and the two backup paths.

Keep **Store**, **Write to device**, **Sync**, and firmware operations out of
this test. If a selection fails, the attachment changes, or a saved slot
differs, stop the trial and record the last verified slot and session log.
Use the approved restore procedure.
