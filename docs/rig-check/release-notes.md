# Rig Check release notes

Rig Check walks you through tests of a PODxt Live and Variax rig one
explained, confirmed step at a time and writes a text report. Catalogue:
[catalogue](catalogue.md) (version 1.7) and [device-message coverage](coverage.md).
The macOS app uses direct USB without a Line 6 MIDI driver.

## Release (0.9.0, catalogue 1.5)

- Practice exercises the steps on simulated devices.
- Real mode supports the PODxt Live and Variax. Every device and guided
  step has its own Run confirmation. The
  start notice, save notice, and unverified Variax firmware notice remain.
- Reads and guided checks precede live edits and stores. All applicable
  earlier steps must pass before a save is offered, and every save requires
  its exact typed confirmation. A silent save waits two minutes following
  the protocol cleanup and ends with USB release.
- The full PODxt library backup (2.5) covers the standalone bank read
  (formerly 2.4). It still compares channel 1A with step 2.3, verifies the
  playing tone, and supplies the backup required by the PODxt save.
- Audio streams (8.2–8.5) remain closed. PODxt step 2.7 compares the
  identity captured in 2.1 offline. The device crate's separate addressed
  evidence sweep uses a separate switch. A physical action
  for Variax CC 84 is pending.
- Real runs capture evidence automatically. In practice, use `--evidence`
  to save the verified backups used by the write checks.
- Start with the preset and channel you are playing. Rig Check reads the
  PODxt's current channel and compares the playing tone with the saved tone.
  It identifies the Variax preset by matching the captured working program
  to the saved programs. If there is no match or more than one, it asks you
  to move the guitar selector away and back. Unsaved edits appear in the
  report and do not block later steps on their own. Step 6.2 restores and
  verifies the captured starting buffers.
- The output trim check raises the level near its minimum. The
  alternate-tuning check changes the low string even when alternate tuning
  is already on, and skips acoustic and sitar presets.
- Rig Check uses the built-in Variax model library for the engine, audition,
  trim, and tuning checks. Use `--engine-folder DIR` to select your own
  manifest and reference models. If the selected model data is missing,
  0.3, 4.3–4.5 and 5.3 skip as not applicable. Other checks and saves
  remain available when their own requirements are met.
- The report is local and redacted. New reports, run state and run evidence
  go to `Documents/Rig Check/report/`. A report copy picker starts in
  `report/copy/`. Session logs go to `log/rig-check/`. Open earlier reports
  from the launch screen and keep their checkpoints and evidence in place
  when continuing them.

## Packages and approval

The [unified release guide](../release-build.md) describes the current
three-platform packages and their profiles. The separate Linux Rig Check
portable folder can still be built with `packaging/rig-check/build-linux.sh
OUT`; it includes a launcher, catalogue, coverage, these notes and checksums.

- **Linux:** the release tarball includes Rig Check. The owner USB profile
  includes the device connection; the offline profile supports Practice and
  computer-only checks. See the [Linux package guide](../guides/linux-package.md)
  and the unified guide for the current routes.
- **macOS:** the universal DMG contains ad-hoc signed, non-notarized apps.
  Drag the apps to Applications. On Catalina, right-click each app and choose
  Open, then confirm. On current macOS, try to open each app once, then use
  System Settings > Privacy & Security > Open Anyway. Each new downloaded
  release needs approval again. The DMG also documents an `xattr` fallback for
  a copy you trust. The offline profile supports Practice and computer-only
  checks; the owner USB profile includes direct USB. See the
  [macOS package guide](../guides/macos-package.md).
- **Windows:** extract the complete unsigned offline ZIP. If SmartScreen
  blocks an app you trust, choose More info, then Run anyway. Rig Check offers
  Practice and computer-only checks; the Windows device connection is not
  available in this package. See the
  [Windows package guide](../guides/windows-package.md).

Package availability and offline checks do not establish native startup or
hardware acceptance. Native Windows smoke and broader macOS hardware
acceptance remain pending. The final installer format, macOS settings shortcut
and final-publication requirements remain open under #209.
