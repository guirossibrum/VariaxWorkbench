# PODxt Live Tone Locker and Sync owner test card

**Not approved.** Sync, setup stores and channel switching each await a
separate owner decision. The #222 whole-tone and store test stages remain
unapproved. Approving the #222 tone store alone leaves the separate setup
and Sync locks closed. This card is a proposed procedure for a later owner run.

## Offline rehearsal

1. In the PODxt tab, use **New tone**, **New bundle**, and **New collection**.
   Save each as a new file. The new tone uses the supported PODxt Live fields
   of Line 6 Edit's starter tone, with Variax linking explicitly off.
2. Open a copied PODxt library, export its HTML tone list, and check escaping
   with a tone name containing an ampersand. Keep all original files.
3. A backup bundle uses the Line 6 Edit `L6BA` structure with `HEAD`,
   fixed `BANK` lists and 128 `L6PA`, 107 `L6AS`, and 64 `L6FS`
   entries in device order. The original Java file reader loaded all 299
   generated entries. Workbench generates its own optional metadata and
   does not reproduce Java's generated timestamps. Use the verified raw
   Device Check backup for store authorization and byte comparisons.

## First owner Sync run after approval

1. Close other software using the rig. Wait for automatic PODxt Live 3.01
   identity. Keep the Variax link off for the store trials. Make two
   complete Device Check backups, verify both manifests and compare all
   299 stored entries.
2. After Refresh, check 128 channels, 107 amp setups and 64 FX setups in
   **Tone Locker**. Open one setup of each kind in the file editor and
   compare the saved copies. Save the current image with **Get Bundle**.
   Use **Backup Device** for a separate fresh read, and open the resulting
   file in Line 6 Edit offline.
3. Copy a device tone into the file browser, drag a compatible file to a
   device slot, and use **Stage rename**. Confirm that staging leaves the
   device unchanged. Choose **Read unmodified from device** and confirm the
   selected slots return to the stored values. With an edit staged, request
   to close the tab and choose **Keep working** at the warning.
4. For the first setup store, use **Store original to slot** with the chosen
   setup bank and its original slot. Choose the verified backup and type
   the exact prompt, for example **STORE PODXT AMP 1** or **STORE PODXT FX
   1**. Wait for acknowledgement, then verify the slot bytes with a separate
   complete Device Check backup and compare it with the baseline.
5. On a separately approved Sync trial, stage edits on the approved slots
   and choose the verified library backup. Use **Sync** to include only the
   intended slots, choose **Write selected to PODxt Live**, then confirm the
   block once. Check that the acknowledged slots leave staging. On separate
   approved trials, verify a PC when the current patch is synchronized and
   the edit-buffer send when the current patch stays staged. Run a separate
   complete Device Check backup and compare all 299 slots against
   the baseline, including unchanged slots and writable setup entries.
6. A negative acknowledgement, transport failure after dispatch or silence
   leaves the sent slots uncertain. Stop the trial, retain the staged edits
   and record the error. Any restore or new attempt needs its own decision.


The channel-change review shows the linked model in the destination and
warns about a different recall. Owner evidence covers standalone recall
with USB disconnected. The Tone Locker's channel control stays at review
only until an editor channel-switch gate is available and approved.

## Compatibility check

From this worktree, using the local ignored Line 6 Edit extraction and JDK:

```sh
artifact_root=../..
jdk="$artifact_root/.tools/jdk/bin"
classes="$artifact_root/analysis/extracted/rea-full/line6-edit-3.06.0-win/embedded-zip"
output="$PWD/analysis/issue-223/oracle"
mkdir -p "$output"
"$jdk/javac" -cp "$classes" -d "$output" scripts/VerifyPodxtLocker.java
"$jdk/java" -cp "$output:$classes" VerifyPodxtLocker "$output/java.l6b"
PODXT_LOCKER_ORACLE_INPUT="$output/java.l6b" PODXT_LOCKER_ORACLE_OUTPUT="$output/rust.l6b" \
  cargo test --locked --offline --all-features --lib parameters::wire
"$jdk/java" -cp "$output:$classes" VerifyPodxtLocker check "$output/rust.l6b"
```

Use a new output path for repeated exports. Both the Rust harness and the
Java check operate on synthetic tones, with device constructors bypassed.
Read and write protocol limits remain as described in the
[#222 test card](podxt-store-test-card.md).
