# PODxt Live installed-pack reply framing

This [#282 checkpoint](https://github.com/guirossibrum/VariaxWorkbench/issues/282#issuecomment-7221007895)
compares the historical offline decoder at `47762b99` (introduced by
`d7047497`) with the current app's read-only installed-pack status path. The
wire layout below uses zero-based offsets and describes bytes at the reply
matcher, after any transport normalization.

| Field | Historical `Packs::from_reply` | Current receive paths |
| --- | --- | --- |
| Total length | Exactly nine bytes. Reject a short slice, a slice with extra bytes, or concatenated messages. | Exactly nine bytes per assembled SysEx event. One packet can contain multiple events. |
| Bytes 0–5 | Require `F0 00 01 0C 03 0E`. Reject a different start, manufacturer, family, or message type. | Same prefix check. The eight-byte query is rejected by length. |
| Byte 6 | Ignored. The archived example describes `01`; the function accepts any byte here. | Ignored after stream assembly. Existing fake replies also use `00`. |
| Byte 7 | Return the byte unchanged as `Packs`. The historical helper reports bits outside the named low four separately. | Return or publish the byte unchanged. `Packs::names` lists only the known bits. |
| Byte 8 | Require `F7`. | The matcher omits an explicit end check because the MIDI assembler emits SysEx only on `F7`. |

The receive paths use [the MIDI assembler](../../crates/line6-devices/src/midi.rs).
It joins fragments across reads, ends a frame at the first `F7`, and handles
MIDI status bytes before matching. Channel status and system-common status
interrupt a partial SysEx, a new `F0` restarts it, and realtime bytes are
removed. The assembler therefore delivers only seven-bit interior bytes. The
historical slice decoder bypasses assembly and accepts high bytes in positions
6 and 7, even an embedded `F7` or a synthetic `FF` mask. A nine-byte slice
with a wrong final byte also passes both current bare predicates, though it
cannot reach them as a nine-byte assembled SysEx event. These differences
matter at the input boundary of a standalone parser. The native PODxt USB
adapter can normalize an incoming `F2` to `F0` before assembly.
[USB normalization](../../crates/line6-devices/src/transport/usb/podxt.rs)

## Current consumers

- The family `query_packs_checked` waits with `is_packs_reply` and reads byte
  7. The app library backup delegates through `read_packs_checked` and uses
  the names and raw mask in its report. Family live-edit and transfer paths
  also use the shared query for model checks.
  [Family query](../../crates/line6-devices/src/family/podxt/mod.rs)
  [App library backup](../../src/library_backup.rs)
- The editor diagnostic uses the same predicate in `ReadCommand::Packs` and
  publishes `ReadUpdate::Packs` to the editor.
  [Diagnostic read](../../crates/line6-devices/src/family/podxt/live_read.rs)
  [Editor consumer](../../src/families/podxt/editor/live_panel.rs)
- The app's Device check live-test code has its own matching predicate and
  reads byte 7 for model checks.
  [Device check query](../../src/podxt_live.rs)

## Proposed shared contract and tests

If a caller needs a standalone parser, give it one already assembled SysEx
reply. Require the length, prefix, and final `F7`, and require bytes 6 and 7
to be seven-bit data. Leave byte 6 unconstrained within that range and retain
the full seven-bit mask, including unnamed bits. The seven-bit rule is
inferred from the current assembler. Product identity, request correlation,
and the caller's reply-wait policy belong to the surrounding session. The
mask describes a reported status. Its firmware-side producer is still
unverified.

The fake-link tests exercise the three existing receive paths with generated
bytes. For any future standalone parser, add a direct table covering empty
and truncated input, the eight-byte query, extra and concatenated frames,
each altered prefix byte, missing or embedded `F7`, and high bits in either
data position. Accept byte 6 values `00` and `01`, and verify exact masks
`00`, `0F`, `10`, and `7F`. Keep stream tests for split replies and
malformed traffic, so parsing and request selection remain separately covered.

Sources for this comparison are the committed Rust consumers above at
`e7f23513` and the authored decoder and synthetic example at
`47762b99:crates/line6-devices/src/family/podxt/mod.rs` and
`47762b99:examples/pack_frames.rs`. The historical example supplies the
reported `01` shape. Fixture bytes are generated from the host framing and
the existing request template. No vendor archive content is needed to
reproduce these code-level results.
