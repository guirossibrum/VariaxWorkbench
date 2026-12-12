# Short guided guitar check

The future commissioning routine targets about five minutes. It checks the guitar's
physical model selector and pickup switch, volume/tone sweeps, an 18-note spot
sample with low/high-note sustain tails, bends/vibrato, and optionally an
existing alternate tuning. A full neck sweep is optional. Let selected notes
ring as part of the sample. Longer body-specific decay and bend-during-decay
comparisons remain pending in [#33](https://github.com/guirossibrum/VariaxWorkbench/issues/33).
Use an existing preset for this routine.

The initial Rust terminal app is an **offline workflow rehearsal**. It displays
instructions and records whether you understood them, had a problem or skipped.
It does not currently receive guitar controls, record audio, recognize pitch or
verify switches/knobs. Keep the equipment disconnected during rehearsal. The
instructions to move controls and play notes describe the future authorized session.

Preview the plan:

```sh
cargo run --bin variax-check -- plan
```

Try the prompts and save a report locally:

```sh
mkdir -p target
cargo run --bin variax-check -- rehearse target/check-rehearsal.txt
```

Enter `ok`, `problem`, `skip` or `quit`. EOF also ends the session. Every step after
cancellation remains NOT RUN. Reports include version/time and explicitly mark
hardware recognition and audio behavior UNVERIFIED. Reports are created atomically
and never overwrite existing files. Choose a new filename for another rehearsal.
`target/` is ignored by Git; rehearsal reports are disposable. No live mode or runtime unlock exists.

## Control evidence reconciliation

The rows below compare the requested quick check with the existing Rig Check
and Follow behavior in [#275](https://github.com/guirossibrum/VariaxWorkbench/issues/275)
and [#260](https://github.com/guirossibrum/VariaxWorkbench/issues/260).
They are a **coverage map**, not instructions to connect equipment or a hardware
pass for this rehearsal. The fake tests cited here establish software behavior
only; native physical-action evidence remains scoped to the route and build
actually reported in the [Follow test card](follow-test-card.md).

| Control | What the existing check observes and its source | Expected result and remaining gap |
| --- | --- | --- |
| Model selector | A decoded Variax Follow Program Change identifies a logical bank and preset position. Rig Check 7.1 asks for one named target and the return, then compares full reads with the 3.4 backup. [Guided implementation](../../src/rig_check/guided.rs), [Follow fake](../../crates/line6-devices/src/family/variax/follow/tests.rs), [#275](https://github.com/guirossibrum/VariaxWorkbench/issues/275). | The target and return are observed and the compared programs match under the existing checksum and live-position rules. The preflight can report an already-matching state without observing a movement. One logical program notice does not identify which physical control moved, establish every selector position, or prove the preset's body. |
| Pickup switch | The same decoded program change maps to a bank/position; the [address mapping](../reference/variax-300-600-capabilities.md#mismatches-and-verified-distinctions) and [Follow card](follow-test-card.md) document its scope. | A changed logical position can be compared with a declared action when the action is isolated. The decoder has no separate pickup-switch event, and 7.1 does not individually test all five positions. An unchanged, missing or ambiguous notice leaves physical-switch recognition unverified. Read body and pickup settings separately from the preset; a position is not proof of the saved body or pickup model. |
| Volume | Rig Check 7.2 collects decoded Variax Follow CC 7 values and records their minimum and maximum; see [guided code](../../src/rig_check/guided.rs) and [Follow fake](../../crates/line6-devices/src/family/variax/follow/tests.rs). | The existing 7.2 automatic completion requires observed endpoints 0 and 127 for volume **and** tone. A missing endpoint or no matching event does not pass; record what was actually seen. Midpoint, direction and correlation with each declared movement are not checked. |
| Tone | Rig Check 7.2 collects decoded Variax Follow CC 79 values and records their minimum and maximum; Workbench 1.75's tone decoder is static source evidence in the [Follow card](follow-test-card.md#workbench-175-selection-behavior). | The existing 7.2 automatic completion requires observed 0 and 127 for both knobs. It does not verify a midpoint, direction or a saved-tone mode change. The ≤20 / ≥107 near-end criterion belongs to the separate **PODxt six-knob** step 7.5, not Variax 7.2. |

While the person acts, the guided listener waits for the matching decoded event;
its preflight reads occur outside that action window. Detection advances the
current action; a missing result offers Try again, Skip or Stop. The current
checks do not establish the full #34 sequence, timestamps for every declared
action, or reliable detection of duplicates, stale, out-of-order or wrong-control
notices. Do not treat the absence of those classifications as a pass. CC 84
is decoded as tuning-override state, but its physical source on the Variax
600/PODxt route is unknown; it is not evidence of a pickup or tuning switch.

For the existing Rig Check portions, the GUI uses the typed
`RigCheckPrompt::GuidedReady`, `GuidedAdvance` and `GuidedRetry` prompts and
`RigCheckChoice` actions; terminal equivalents are
`variax-workbench rig-check practice NEW_REPORT.txt` for simulation and
`variax-workbench rig-check run` for an operator-run real check. The editor's
`EditorAction::Follow` maps to `variax-workbench device follow variax --yes`
([CLI inventory](../cli-coverage.md)). Those are existing Follow/Rig Check
routes, not an implementation of the #34 quick-check GUI. The separate
`variax-check plan` and `rehearse` commands above remain offline feedback only;
the integrated quick-check GUI and its parity remain tracked by #34.

The future integration is tracked by [issue #34](https://github.com/guirossibrum/VariaxWorkbench/issues/34),
after the authorized integration and audio prerequisites. It must distinguish:

- Timestamped decoded device observations, compared with declared physical actions.
- Audio measurements, compared with expected string/fret/tuning and bend trajectories.
- Your own observations of sound and control behavior.

A confirmation click cannot substitute for either of the first two. It is not yet
established whether every physical control has usable telemetry; unsupported or
unreported controls must be labeled rather than fabricated. A physical selector
position alone does not establish body identity because presets can have changed.
Mixed USB audio also does not establish that per-string data is available.

The brief note/bend/tuning routine is a commissioning spot check. It does not
replace the larger offline test matrix in #33 or prove that every fret/model,
firmware recovery, or any future hardware operation is safe. Returning knobs to
their starting positions is not a verified restoration of device state.
