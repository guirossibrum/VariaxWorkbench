# Rig 1 hardware gates

The G1–G8 gates describe operation boundaries for the PODxt Live and Variax
600. Each device path goes through its gate, and a gate closes again by
setting its constant to `true`. Build configuration determines which
paths are available.

Community members with supported gear can use the linked test cards under
the [existing disclaimer](../README.md#safety). Agents never open USB, MIDI
or audio devices. Their tests use captured data and fake transports.

## Gate matrix

### G1 — OS-level discovery

- **Operation:** Read the USB IDs, kernel-cached descriptors, and ALSA card list
  already exposed by Linux, as scoped by [issue #125](https://github.com/guirossibrum/VariaxWorkbench/issues/125).
- **Application traffic:** None from the app. This stage sends no app-originated
  request. Kernel startup traffic is recorded in the G1 ledger from the public
  Linux v7.2.15 source. It was not observed live.
- **System changes:** None by the app. The stock kernel drivers remain as
  installed; no bind, unbind, detach, module patch, or install is part of G1.
- **Prerequisites and tracking:** Authorization record:
  [G1 ledger](hardware-gates/g1.md) ([issue #131](https://github.com/guirossibrum/VariaxWorkbench/issues/131)).
  Gate issue: [#125](https://github.com/guirossibrum/VariaxWorkbench/issues/125).
  The build that opens only this lock: [#158](https://github.com/guirossibrum/VariaxWorkbench/issues/158).
  Supporting ledger and driver decision: [issue #112](https://github.com/guirossibrum/VariaxWorkbench/issues/112),
  [issue #113](https://github.com/guirossibrum/VariaxWorkbench/issues/113),
  and [issue #24](https://github.com/guirossibrum/VariaxWorkbench/issues/24).

### G2 — Device identity request

- **Operation:** One Variax 600 identity request through the PODxt Live
  interface 1, authorized on 2026-11-22 for any user of the same supported
  rig. The procedure is [the G2 ledger](hardware-gates/g2.md).
  [#126](https://github.com/guirossibrum/VariaxWorkbench/issues/126) is scoped
  to that single request and stays open. PODxt Live identity stays separate.
- **Application traffic:** The captured exchange is one universal identity
  request and one Variax 600 3.10 reply. The following settings read is G3
  and is not part of this procedure. The published PODxt Live 3.01 reply has
  no recorded request in the 2026-11-14 files. See
  [the G2 ledger](hardware-gates/g2.md). The user sends the request by
  following section 10. Agents do not.
- **System changes:** The procedure detaches the stock driver from PODxt Live
  interface 1 before it claims that interface. Release runs only after a
  successful claim. Reattach runs whenever detach succeeded, including after
  a failed claim, a failed alternate setting, or a cancel before the send.
  Interface 0 is untouched. The live form needs G2 and does not need G3.
  The consent screen names the gates the build can run. Step 2's Yes button
  says it sends one Variax identity request. No stays the default. Step 2 is
  offered only after a fresh step 1 pass for one PODxt Live with the POD
  driver on interface 0 and the Variax driver on interface 1, either spelling.
  Close wins before that exchange starts. Once Yes has started, the window
  cannot cancel it. After the driver is given back, Linux's own
  `snd-usb-variax` startup traffic is not a second request from the app.
  The step 2 report is saved before Device check starts over for the
  follow-up step 1. The test card is section 10 of the G2 ledger.
  The app opened from a normal build includes the identity check. The corner
  shows build 16. If Device check still says only gate G1 is open, that copy
  is older. The app does not ask for a password. Yes on a step accepts the
  risk for that step. If Linux refuses the open, the question is not sent
  and the guitar driver is not detached. Step 3 reads both families. Step 4
  stays locked. On This computer, Device check also offers a Variax library
  backup and a PODxt Live library backup. The Variax backup changes presets
  while it reads, then tries to switch back. Nothing is written back.
  #114 stays open under the one-rig exception in section 7.
- **Prerequisites and tracking:** G1, the one-rig exception to #114, and the
  procedure in the G2 ledger. #112 stays open. Outstanding
  G2-specific items are listed in section 9 of that ledger.

### G3 — Current-preset metadata read

- **Operation:** Read and display current settings only; the result is not a
  backup. See [issue #127](https://github.com/guirossibrum/VariaxWorkbench/issues/127)
  and [issue #115](https://github.com/guirossibrum/VariaxWorkbench/issues/115).
- **Application traffic:** Device check step 3, in build 12, reads the Variax
  current settings (session on, two metadata blocks, session off) and the
  PODxt Live current tone. Nothing is written. Step 4 stays locked. The
  editor's Fetch stays off. Issue #112's broader sequence is not this step.
- **System changes:** The proposed procedure uses the same temporary
  interface-1 detach/claim/release/reattach boundary as G2. It does not include
  preset switching or persistent writes.
- **Prerequisites and tracking:** G2, issue #115's reviewed read path, and the
  procedure in issues #112 and #127.

### G4 — Audio capture

- **Operation:** Open an ALSA capture stream for PODxt Live Record Send 1–2 and
  record a take, as planned in [issue #128](https://github.com/guirossibrum/VariaxWorkbench/issues/128).
- **Application traffic:** Opening and reading an audio stream. This requires
  separate explicit authorization for audio capture; no stream has been opened
  by this documentation or its offline tests.
- **System changes:** The planned app behavior does not change routing,
  monitoring, or device settings. The host's actual stream negotiation and
  physical behavior remain unverified; see [PODxt Live USB audio](reference/pod-usb-audio.md)
  and [issue #118](https://github.com/guirossibrum/VariaxWorkbench/issues/118).
- **Prerequisites and tracking:** G1 plus issues #117, #118, and #128, plus the [Linux audio test card](hardware-gates/g4.md).

### G5 — Full backup read

- **Operation:** Acquire and independently verify a comprehensive backup under
  [issue #23](https://github.com/guirossibrum/VariaxWorkbench/issues/23).
  Owner-run checks verified the preset and tone library backups. The earlier
  broader DSP read timed out, so a verified full device backup remains pending.
  See the [capture report](research/report.md).
- **Application traffic:** Device check on This computer reads the Variax
  library and the PODxt Live library. The Variax backup identifies the guitar
  with the existing retry behavior, enables PODxt Live Variax messages,
  opens the guitar MIDI session, and reads the current settings. It follows
  each program change immediately with two `0x3C` reads (2,500 ms each),
  then reads the bank name with `0x6D` (1,000 ms) after each bank's fifth
  preset. It stops at the first failed read, attempts a read-verified switch
  back, closes the session and attempts the PODxt Live release. DSP stays
  on. The `0x6D` query is a G5 read, while `0x6C` bank rename requires G7.
  See the [backup layout and offline checks](guides/device-check.md#variax-library-backup).
  The PODxt Live backup reads stored tones and setups by memory location
  while the current tone remains selected. Both backups leave device
  storage untouched. The editor fetch and step 4 stay off.
- **System changes:** The Variax sweep temporarily selects stored presets
  and opens bridge and guitar MIDI sessions. The device library backups
  cover preset settings and stored PODxt tones and setups. Issue #23 tracks
  the broader backup and recovery requirements.
- **Prerequisites and tracking:** Current native prerequisites are the timeout
  diagnosis in [issue #119](https://github.com/guirossibrum/VariaxWorkbench/issues/119),
  the full-backup specification in [issue #120](https://github.com/guirossibrum/VariaxWorkbench/issues/120),
  and the G3 procedure in [issue #127](https://github.com/guirossibrum/VariaxWorkbench/issues/127).
  [Issue #16](https://github.com/guirossibrum/VariaxWorkbench/issues/16) is the
  completed offline source review. Issue #23 tracks backup planning and any
  future captures using its specified procedure. Issue #22 remains
  a later G6/G7 write-readiness prerequisite, not a G5 prerequisite.
- **Static evidence for #119:** The 3.10 `0x3C` handler reads the current preset
  buffer. Its address calculation includes DSP words 0–850 and has no explicit
  bounds guard. Physical readback beyond the existing metadata pairs remains
  unverified. [Dispatcher trace](research/firmware-variax-dispatch.md#answer-for-119).

### G6 — Edit-buffer write

- **Operation:** Change the settings in the playing buffer without storing
  a preset. The [PODxt edit-buffer](test-cards/podxt-live-edit-test-card.md) and
  [Variax audition](test-cards/variax-diff-listen-test-card.md) test cards describe
  the operations and restoration checks.
- **Prerequisites and tracking:** The coefficient-parity decisions in
  #6/#22 and the procedure for the action. Follow any evidence requirements
  on the applicable diagnostic test card.

### G7 — Store or restore

- **Operation:** Store or restore persistent preset data. Restoration is
  itself a device write.
- **Prerequisites and tracking:** The coefficient-parity decisions in #6/#22,
  the applicable gates, consent and destination confirmations. Under
  [#470](https://github.com/guirossibrum/VariaxWorkbench/issues/470),
  the app remembers Yes or Skip for its first library backup offer. Later
  editor stores can proceed without a backup. The
  [Variax](test-cards/reso5-store-test-card.md) and [PODxt Live](test-cards/podxt-store-test-card.md)
  test cards detail the procedure and evidence.

### G8 — Firmware maintenance

- **Operation:** Future device-specific firmware inspection, update, or
  maintenance planning under [issue #30](https://github.com/guirossibrum/VariaxWorkbench/issues/30).
  G8 is Phase 8 and outside the current phase.
- **Application traffic:** Firmware installation and reset are outside the product scope.
- **System changes:** Firmware installation would alter persistent device
  software. This page authorizes no download, install, reset, or update.
- **Prerequisites and tracking:** Device-specific validation and backup/recovery
  work in issues #16, #17, #18, #22, and #30, for future research. No cross-family firmware compatibility is assumed.

## Verification limits

The gate descriptions record operation scope. Physical results, recovery
evidence and audio verification are tracked in the [status ledger](status.md)
and [roadmap](roadmap.md).
