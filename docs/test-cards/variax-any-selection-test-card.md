# Variax store from another selection (#238)

Rungs 4a–4c passed on 2026-11-25. The owner dropped rungs 3a and 3b.
The live approvals for another hardware pass are disabled.
Use a Variax 600 on firmware 3.10 and a PODxt Live on firmware 3.01.
Keep power stable and leave the preset selector and the PODxt channel alone
while the tool is running.

| Rung | Mode | Flash slot and MIDI program | Source | Recorded result |
| --- | --- | --- | --- | --- |
| 4a | `listen` | 14, Spank 1, MIDI 69 | `Stratocaster - edited.vwm` with Alternate Tuning enabled | **Owner run passed 2026-11-25 (tuning enabled)** |
| 4b | `store` | 14, Spank 1, MIDI 69 | The same tuning-enabled `.vwm` | **Owner run passed 2026-11-25** |
| 4c | `restore` | 14, Spank 1, MIDI 69 | #236 `14-Spank-1.bin` | **Owner run passed 2026-11-25** |
| 3a | `3a` | 50, Reso 5, MIDI 105 | Archive Reso-5 renamed to `Reso-5 T` | **Dropped by the owner 2026-11-25: covered by #177 1a/1b/2 and #238 4b/4c** |
| 3b | `3b` | 50, Reso 5, MIDI 105 | Archive Reso-5 | **Dropped by the owner 2026-11-25: covered by #177 1a/1b/2 and #238 4b/4c** |

## Offline check

Use the complete #236 backup `variax-full-library-20261124T234218Z` and the
fingerprinted 3.10 archive. The check prints the upload hash, the expected
image hash, and the settings diff against the target's backup. Review each
changed parameter before confirming any future live run.

```sh
cargo run --offline --locked --no-default-features --features owner-reso5-test \
  --bin variax-reso5-test -- --check any-selection MODE FLASH_INDEX FULL_BACKUP ARCHIVE.vxf SOURCE MODELS.tsv LOG_ROOT
```

For 4c offline checks, pass the same `Stratocaster - edited.vwm` source
and corrected model manifest used for 4b. Quote the source path. The tool
uses the source to reconstruct the current slot image. The restore bytes
come from `14-Spank-1.bin` in the verified #236 backup. For 3a and 3b, pass
`archive` as SOURCE and `-` for the unused model manifest. In generic
listen and store modes, use `archive` for the target's factory program,
`archive:NN` for a different factory program, or a checksummed backup
`.bin` as SOURCE. Flash indices run from 0 through 59.

## Run on hardware

Start on a different unedited preset for a store. The following example
uses **Reso 4** as the starting preset and **Spank 1** as the target.
The tool prints your actual preset names. A clean full read takes about
seven seconds. Retries can lengthen any wait. Wait until the exact
confirmation phrase appears on its own line. The tool discards input typed
before that prompt. A mismatch shows the received text next to the expected
phrase and leaves up to two more attempts.

| Step | HEAR before the step | SEE before the step | Result after the step |
| --- | --- | --- | --- |
| Check the PODxt Live | Your current preset stays selected while the tool checks the rig. | Wait for the PODxt Live check. Nothing to type. | PODxt Live verified. |
| Identify | Your current sound stays selected during the Variax identity and full-buffer checks. | Wait for the starting preset's name. Nothing to type. | Starting preset is Reso 4, verified. |
| Check target | Spank 1 replaces Reso 4 while the tool reads it, then Reso 4 returns. | Wait for the Spank 1 result and the return to Reso 4. Nothing to type. | Spank 1 matches the expected current program. |
| Return before upload | Reso 4 returns and stays selected. | Wait for verification. Nothing to type. | Back on Reso 4, verified. |
| 4a confirm and verify | Reso 4 stays selected until you confirm. The edit then plays while the tool checks it and while you audition it. | Type `LISTEN SLOT 14 Spank 1` to load the edit temporarily. Wait for **Play now**. | The working buffer matches the edited program. |
| 4a play and return | The prompt compares the edit's body, pickups and tuning with Reso 4. The edit stays loaded until you finish. | Play strings only. Leave the knobs and selector alone. Type `RETURN TO ORIGINAL` when finished to reload and verify Reso 4. | Back on Reso 4, verified. The summary says the edit was sent and nothing was saved. |
| Store confirm | Reso 4 stays selected until you confirm. The sound may change during upload and the save wait. The tool then checks the target and returns to your starting preset. | For 4c, type `RESTORE SLOT 14 Spank 1`. For another rung, use the displayed mode and target. Wait up to 15 seconds for the save reply, then wait for verification. Leave the guitar controls alone. | The guitar confirmed the save to Spank 1. |
| Verify saved target | The tool reloads Spank 1 for a full read and settings check, followed by Reso 4. | Wait for the saved-image and settings checks. Nothing to type. | Spank 1 matches the expected saved sound and settings. |
| Return after store | Reso 4 returns and stays selected. | Wait for verification and the final summary. Nothing to type. | Back on Reso 4, verified. The summary names what was sent, saved and selected. |

The tool refuses a missing or ambiguous starting-image match. Slot 50
uses the verified post-#177 factory image `90d79131…8164`. Rung 3b
expects the renamed factory image from 3a. Rung 4c expects the stamped
image from 4b (`2a21d1a4…`) and must reproduce `14-Spank-1.bin` byte for
byte (`4e6b812d…`).

The first 4a run used `Stratocaster.vwm` with Alternate Tuning off. The
successful repeat used `Stratocaster - edited.vwm`, with offsets of
+1/-1/+1/-1/+1/-1 semitones. The owner heard the edited tone and tuning.
The working image has SHA-256
`91e020845ef238267a9cf91bdc8c2442b2367695e62f5a250f312d04b037e9bd`.

The 4a audition checks all 1,092 words after the temporary `0x43` upload.
A store uploads with `0x43`, waits 100 ms, sends `0x61` once, and waits up
to 15 seconds for `0x71`. Cancellation is honored before `0x61`. After
confirmation, the verification checks the full stamped image and all 192
settings bytes, followed by a byte-for-byte check of the starting preset.

## Stop and report

Stop on any mismatch, transport error, refused confirmation, or changed
sound outside the audition. Keep the log and completed chunks. The tool
attempts to return to the identified snapshot after a failed preflight,
audition, or cancelled upload. It will not retry a store.

If `0x71` is silent, **HEAR:** the edit may remain loaded. Keep the rig
powered and untouched for two more minutes. **SEE:** wait for the stop
message, then follow the guitar check and backup instructions. The tool sends no further selection or read requests. Then check
whether the guitar responds, take a Device check backup if it responds,
and report with the log. If it does not respond, report before powering off.
The tool names the affected 20-slot group and its spare. For slot 14,
do not store in 0–19 until spare 60 is known blank. For slot 50, do not
store in 40–59 until spare 62 is known blank.
