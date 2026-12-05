# Bounded receiver and session simulation

The Rust `simulation` module is an in-memory protocol/control-flow model for
issue #18. It has no device handle, physical transport, device firmware CPU,
flash image, OS adapter, real timer or recovery implementation. It cannot open
USB, MIDI or audio. The existing physical locks and absent live backend remain
unchanged. This is not a complete PODxt Live or Variax emulator.

## Evidence and independent checks

The source map is [update/recovery research](update-recovery.md). The Variax
application receiver was statically traced in the archived 3.10 image. Selected
boot-code receive loops were traced separately. The original updater's host
packing was exercised in bounded private x86 emulation with intercepted calls;
its derived reference is `research/updater-oracle-reference.json` (46 cases).
The Rust tests compare independently generated synthetic stream hashes, send
counts and relevant fragment lengths to that reference. They do not copy vendor
code, firmware, saved packets or user settings into the test suite.

The sender descriptions and receiver parser have separate traversals.
Reusing the same new Rust codec on both sides is not sufficient evidence.
A shared bug could make sender and receiver agree. The host reference
corroborates packing, not all receiver semantics. Receiver intent ordering
comes from static firmware instructions, not firmware execution or an observed
physical state. The test-only JSON reader uses the already locked
`serde_json` version; it adds no production core dependency.

## Implemented model

| Component | Supported scope | Limits |
| --- | --- | --- |
| Container candidate | Existing L6FF inspector, embedded MD5, declared product/version, source and expanded-image SHA-256 | No signature, exact archived-file requirement, installability or preservation claim |
| Variax main code | Command 0x60, six low-first count nibbles, low-first 24-bit words, additive 24-bit checksum, terminator | Nonempty aligned input; model cap 32768 words; programming helper effects unmodeled |
| Variax boot region | 0x6F operand 2, 16384 high-first encoded bytes, additive byte checksum, terminator | No entry into boot code, ROM, bank switching or reboot |
| Variax user patches | 0x62, 60 payloads of 3276 bytes and three 16-byte group trailers | 4096-byte source-slot profile only; internal preset checksums/semantics not validated |
| Variax factory templates | 0x67, 50 payloads of 2619 bytes | Internal preset loading, calibration and audio unmodeled |
| Explicit erases | 0x63/0x68 application-mode commands; intent before terminator | No physical sectors, erase timings, polling or success proof |
| POD host segment | 0x6D, up to 64 big-endian words per packet, 6/6/4-bit packing, all-FF child-writer skip | Hash/count summary only; no POD DSP receiver, acknowledgment or flash model |
| Virtual POD/guitar metadata | Logical interface 1, identity, enable, two ordered blocks, disable, fragmented/realtime framing | Logical routing only; no USB endpoint/driver or audio behavior |

The Variax stage is selected explicitly. Application mode is the default scenario
assumption. Boot-code mode admits only main/boot receive loops; it rejects preset
and full-bank erase operations because its sector handler differs. Neither mode
is detected from hardware. `recover()` always returns `UnsupportedRecovery`.
Unmodeled POD receive operations fail explicitly.

This model handles one selected transfer stage at a time. It does not orchestrate
a complete host update or infer which regions to install. The original parent
can erase before a transfer, preserve or replace user regions according to flags,
and visit factory/user regions in table order. The archived Variax image places
factory before user. Ordinary recovered asynchronous flags do not select the
boot stage merely because the image contains one. A blank POD child writer
sending nothing does not establish that its parent skipped erase.

## Intent, replies and faults

Main/boot payloads are buffered and checked before recording programming intent.
User/factory handlers call programming-like helpers during reception, so a
truncated or damaged stream can already have programming intent. Explicit erase
handlers are entered before their final terminator check. A malformed terminator
is therefore not a general promise of no prior effect.

`programming_intent_bytes` counts input associated with programming-like calls,
not completed writes. `erase_intent` covers explicit erase commands only; false
does not exclude erase inside programming helpers or earlier host stages.
`possible_persistent_change()` reports intent within this selected model stage;
false is not evidence of an unchanged physical device.

`ModeledReply` and `modeled_acknowledgment` describe the conditional normal path
if unmodeled peripheral helpers return. They are not observed replies. The model
never sets `hardware_safe`, `durability_known` or `peripheral_helpers_modeled`.
Timeout, disconnect and power loss retain prior intent and do not roll it back.
A fault after a modeled reply retains that reply as history while changing the
phase to interrupted; it does not promise durable data or successful recovery.

Input bounds, strict headers/stages and canonical-nibble checks protect the
model. They are not evidence that hardware has the same guards; some original
paths mask noncanonical values. The additive checksums are not authentication:
a compensating payload change can preserve them. User/factory transfer paths
have no equivalent outer packet checksum in this model; that says nothing about
internal DSP-program checksums or whether altered content can load or sound.

## Virtual metadata session

`VirtualControl` supplies synthetic metadata and a synthetic identity revision
ASCII `0001`, deliberately distinct from a saved unit identity. It rejects the
POD logical role and all operations outside the existing read-session allowlist.
The scenario can drop or duplicate metadata, disconnect, cancel, fail cleanup,
and split framed bytes with realtime interleaving. Pauses advance a counter;
there is no real scheduler, latency measurement or delayed delivery model.

Duplicate-response testing exposed an ambiguity in `read_current_on`: the two
metadata replies have no usable address/sequence correlation, so a duplicated
first payload could be mistaken for the second. The client now declines
identical decoded blocks and still attempts disable. Legitimately equal blocks
are also declined because they are indistinguishable. This does not establish
freshness or atomicity for different stale, reordered or mixed replies, and it
does not turn current metadata into a complete backup. No additional request or
opcode was added, and physical access remains disabled.

## Workbench application write transcript replay

The [#175 differential harness](../reference/variax-write-transactions.md#offline-reproduction)
replays 180 intercepted Workbench reference transcripts (60 each for edit,
store and bank name). The host replay reassembles the send fragments and
checks the wire shape through virtual control. Its five rejection fixtures cover
a short full payload, wrong count, missing terminator, a store without a full
upload, and a store after session close. The separate firmware-updater receiver
still reports `WrongStage` for all six application-write opcodes.

The test-only **#25 application receiver** observes the session, full-buffer
and difference commands in those transcripts (360 session commands, 180 full
uploads and 120 differences). The shared projection also runs against
synthetic prefixes whose expected words, completion and ordered
effects come from the [3.10 static trace](firmware-variax-dispatch.md).
The fixtures enter at the handler with bytes delivered by the receive helper.
The session, DSP bypass and bank-name write trailers use the helper's poll input.
An empty queue returns `0xFF`. The flag updates or bank-name commit call
precede the trailer read. `Waiting` means the supplied
prefix ended before the handler could proceed. The model excludes asynchronous
notifications during polling. Subsequent traffic after a stopped prefix and
transport timing remain unknown.

| Opcode | Model assertions | Synthetic cases |
| --- | --- | ---: |
| `0x2A` session | The low bit updates the flag before the trailing read. Empty polls leave the handler waiting with the updated flag. The first delivered trailer byte completes the handler without an EOX check or a handler reply. | 7 |
| `0x4C` DSP bypass | The whole argument byte updates the flag before the trailing read. Empty polls wait. The next delivered byte completes the handler without an EOX check or a handler reply. A parsed zero argument clears the flag. | 5 prefix cases and 1 cleanup sequence |
| `0x43` full buffer | Complete words change as they arrive. A bad checksum preserves the received words without reload or reply. A bad trailer emits `0x66`. A valid upload requests reload without a reply. | 5 |
| `0x3B` difference | Count then start, zero-count continuation in the traced emulator, partial headers and words, and an early terminator treated as word data. At a run boundary the terminator produces `0x71` before reload intent. | 5 |
| `0x6C` bank-name write | An incomplete name never reaches commit intent. A complete 18-byte name does, even without a trailer. The model records trailer availability on the path where the commit helper returns. | 5 prefix cases |
| `0x6D` bank-name read | A terminated read observes the fixture's selected RAM name. The host trace can contain an attempted rename while the delivered read still observes the prior name. A matching read establishes the RAM value. The outcome after a wrong trailer stays unknown. | 1 sequence with mismatch, match, missing trailer and wrong trailer |

The existing device-crate tests retain the legacy terminal-run and
unknown-baseline comparisons against the corrected host output. The reference
harness separately checks original host timing and chunk boundaries. Store
reply provenance on a real link, physical flash changes and interruption
effects, bank-name persistence, bridge behavior and physical recovery remain
open. The bypass cleanup sequence records the host's attempted clear and
omits that frame from the receiver inputs. Session off leaves bypass set. Delivering the clear to its
handler changes the flag. These assertions cover handler flag and reload
intent. Audible output and physical timing remain unknown.

For bank names, the fixture supplies a symbolic RAM entry. The
[static bank-name trace](firmware-variax-dispatch.md#bank-names-0x6c-and-0x6d)
establishes a whole-table commit call before the trailer and a read from RAM.
The exact selected RAM offset and physical alias with the preset window
remain unresolved. Partial RAM contents, flash contents after interruption,
and the resulting restart behavior remain unknown.

### Preset-store interruption and reply evidence

The test-only `0x61` projection starts after the application handler accepts
an in-range host fixture. The existing host shape checks and updater refusal
remain separate. The [static call order](firmware-variax-dispatch.md#ordered-flash-steps)
stages the spare, marks the target, erases and programs the target, and erases
the spare. The seven path fixtures stop before the first call, stop
during each call, or follow the returning path. An event records a call
attempt. A touched target or spare stays unknown, including after normal
return. The reply path issues `0x71` only after spare cleanup returns.

The reply fixture includes normal completion with loss of the reply. Its
missing observation is identical to the missing reply after an early stop.
A different slot and the difference handler can supply the same unaddressed
reply code, so the observed code alone cannot establish provenance or verify
flash content. The existing host-side #434 tests retain an unknown slot result
when cancellation occurs during the receive poll, even if a reply arrives.
[#434](https://github.com/guirossibrum/VariaxWorkbench/issues/434)

## Validation scope

The existing regression tests compare independent host-reference hashes
and cover the boot, user/factory, erase and virtual metadata cases.

### Main-code receiver fault expansion (#33)

The [original stage and receiver ledger](update-recovery.md#factory-sender-and-normal-firmware-receiver-ledger)
traces the 3.10 application main-code handler at `P:0x14687` into
`P:0x127E`. It buffers low-first words, then checks the terminator and
additive sum before programming-like calls. The private host-method oracle
for `0x100D46F0` independently derived the synthetic send boundaries.
The count field is six nibbles and includes the checksum word. The Rust
model's nonempty payload requirement, 32,768-word cap and strict rejection
of noncanonical values are simulator rules.

Baseline v1 pins the main-code cases in `src/simulation/tests.rs` at
`cf065f059cc235505c43fe370cc93c3f17b5c1b0` (source blob
`a531ca2000d6587aebf172703449ae27365fa527`). The test replays the original
fixtures and keys each case by the fixed main-code stage, mode, operation
and SHA-256 of the exact synthetic input supplied to the model. Truncated
or interrupted inputs include only their supplied prefix. Fragmentation
replays and follow-up assertions add no cases. The 236 baseline cases
include 208 single-bit mutations of the 26-byte synthetic frame.

| Additional main-code inputs | Cases |
| --- | ---: |
| Complete, checksum-matching frames | 31 |
| Truncated prefixes finalized without a terminator | 465 |
| Checksum mismatches in payload or checksum nibbles | 310 |
| Timeout, disconnect or power loss after the count or payload, before reply | 558 |
| Timeout, disconnect or power loss during the header or count | 42 |
| Timeout, disconnect or power loss after a modeled reply | 93 |
| Malformed headers, commands or nibbles | 24 |
| Other modeled commands presented to the main-code stage | 8 |
| Unsupported counts | 8 |
| Terminator before all expected nibbles | 18 |
| Total additional cases | 1,557 |

The 1,793 distinct cases are 7.60 times the baseline. The matrix reuses
the fixed `main_payload` word sequence and the existing private sender
fixture, with no random input. It exercises both mode assumptions and
payloads from 3 to 32,768 words. It checks buffered progress, absence of
new programming intent on refusal or interruption before reply, and
retention of prior modeled reply and intent after interrupting a completed
frame. Diagnostics identify mode, frame size and byte or fault position.

```sh
cargo test --offline --locked --all-features --lib main_receiver_fault_matrix -- --nocapture
```

The test prints the counts and elapsed times for both the v1 replay and
the expansion. Boot entry, physical flash behavior and ROM recovery remain
unsupported.

No DSP audio, sustain, bending, alternate tuning, knob/switch measurement,
physical flash, persistent backup, complete update sequence or ROM recovery was
validated here. Those limits remain explicit in the readiness review and later
issues. Passing this model never authorizes connecting, reading or writing the
irreplaceable hardware.
