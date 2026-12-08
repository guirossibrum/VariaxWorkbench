# Tyler Variax 2.23 handler execution

This is layer 4 of [#506](https://github.com/guirossibrum/VariaxWorkbench/issues/506).
The DSP56300 emulator executed the firmware 2.23 handlers on the
[#505](https://github.com/guirossibrum/VariaxWorkbench/issues/505)
transcripts. The first recording is
[research/jtv-223-handler-replies.json](../../research/jtv-223-handler-replies.json).
That file is the historical pre-summary record. This publisher does not
regenerate it.

The memory-switch catalog is
[research/jtv-223-handler-replies-ms.json](../../research/jtv-223-handler-replies-ms.json).
Each public row keeps the stop, lengths, counts, hashes, reply class,
peripheral address counts, and the on-chip SSH column (`stop_stack`).
Reply bytes, SPI words, flash bytes, and memory words stay in the private
effects file. `effects_sha256` names that file. The private effects use
the synthetic flash and program seed. They are not factory presets and
they are not committed. The iteration-4 diffs are in the main checkout's
ignored `analysis/jtv-506/iter4/effects/`. The earlier SEN rerun's diffs
remain in `analysis/jtv-506/iter2/ms-effects/`. The harness does not write
those directories. Each later run creates a new ignored directory under
`analysis/jtv-506/runs/`.

The CPU is the local `dsp56300-emu` library that was present beside
workbench commit `4e86e4b9` (`research/181-variax-read-dispatch`). That
emulator tree's own HEAD was `aab3649`. A
reimplementation of the handlers would not satisfy this record. The
[receiver simulation](receiver-simulation.md) is an in-memory model and
does not execute firmware. The [3.10 handler notes](firmware-variax-dispatch.md)
trace a different part and a different peripheral. The static 2.23
dispatch remains [firmware-jtv-dispatch.md](firmware-jtv-dispatch.md).

`#504` owns the host level and pitch math. These runs send the transcript
bytes already recorded in `#505`. They do not recompute decibels.

## Labels

| Label | Meaning in this file |
| --- | --- |
| emulated | The emulator executed the firmware instruction and the harness observed the result |
| inferred | The peripheral model supplies a level or a timing the firmware waits for and does not itself produce on this path |
| static | Taken from the instruction listing or the earlier dispatch note, and not re-measured here |
| unverified | The run stopped in an unimplemented emulator mode, or the frame never reached a completed handler |

Cycle counts are emulator cycles. They are not device time.

## Reproduction

The emulator is a local DSP56300 tree and is not part of this repository.
`.gitignore` already ignores `.tools/`. Link or copy that tree so the
checkout contains `.tools/dsp56300-research` at emulator commit `aab3649`.
`scripts/jtv-handler-emu/Cargo.toml` depends on
`../../.tools/dsp56300-research/crates/emu`, relative to the manifest.
Nothing in the public tree names a machine path.

The first fixture matches that unmodified tree. The second fixture needs
[research/jtv-56364-ms.patch](../../research/jtv-56364-ms.patch) applied to
that same emulator commit. The patch is the DSP56364 SC=0 memory switch,
stack extension, and the DMA channel-done model below. Upstream is <https://github.com/xemu-project/dsp56300>
at `aab3649fc452daf03da8b5e36fdc0c308d874101`. Those files are MIT-licensed,
Copyright (c) 2026 Matt Borgerson. The patch header repeats that
copyright and the MIT permission notice from the upstream `LICENSE`.
The shared emulator tree this machine already has is left unchanged.

Stack extension follows the public DSP56300 Family Manual, document
DSP56300FM, Rev. 5, April 2005 (SHA-256
`b2e8e346fe55b05d20ad0e6bc03d45fd1e080d46d9a9cd9540271c0c37f5a31e`).
The PDF stays in the main checkout's ignored `vendor/manuals/dsp56300/`
and is not committed. Sections 4.3.2, 5.4.2, and A.2.5 describe EP, SEN,
XYS, WRP, EOV, EUN, SZ, and the spill and fill. Two points are inference,
because the manual does not state them: SSH is stored at the lower of
the two extension words, and a pop does not read before EP when the
extension is empty. Table A-3's extra delay cycles are not added. A
direct write to SC does not itself spill or fill. The manual's
three-instruction delay after an OMR write is not modeled either.

The harness sets the switch flag on its memory map. After reset it sets
MS, SEN, and XYS, then EP `$0E24` and SZ `$010D`. Reset OMR `$0300`
becomes `$110380`. MA, MC, and bit 21 stay clear. Those are the values
boot would have left: EP and SZ are the immediates at `P:0x66` and
`P:0x68`, XYS is bit 16 at `P:0x69`, and SEN is bit 20 at `P:0x6A`.
SZ `$010D` is 15 plus 254, so the extension is 508 words. From EP that
runs through `$101F`, before the loaded Y image at `$1032`. Static.

The archive is the local `TylerVariax_2.23.vxf`
(SHA-256 `2fef487fa9e16ff0db123d8c7a53ffc8bfdcdf0cf7e100d20f91f305f10f01cf`).
The exporter writes a `JTV1` load image to the main checkout's ignored
`analysis/jtv-506/jtv-223-image.bin`. From a linked worktree, `git rev-parse
--git-common-dir` still selects that main checkout. The image is not
committed. The exporter refuses any other destination.

```sh
ln -s /path/to/dsp56300-research .tools/dsp56300-research
PYTHONPATH=scripts python3 scripts/export_jtv_handler_image.py \
  /path/to/TylerVariax_2.23.vxf
export CARGO_TARGET_DIR="$(git rev-parse --git-common-dir)/../target/shared-builds/506-jtv-handlers"
cargo build --release --offline --manifest-path scripts/jtv-handler-emu/Cargo.toml
"$CARGO_TARGET_DIR/release/jtv-handler-emu" /path/to/jtv-506-runs.json
```

The harness reads `analysis/jtv-506/jtv-223-image.bin` when it is given
only the JSON output path. Pass an image path first to use another file
under the same `analysis/` directory.

`JTV_ONLY` keeps runs whose id contains that string. `JTV_HOST_PROGRAM`
points at a private 1,092-word little-endian file and adds the redacted
host-render step. Leave it unset to skip that step. `JTV_TRACE_COARSE`,
`JTV_TRACE_FROM`, and `JTV_TRACE_UNTIL` print a stack trace and stop; the
fixture was recorded with all three unset. The harness is a research tool.
It is not a product command and it is not in the CLI registry. The stall
mark includes LC and LA, so a delay loop is not treated as a stall.

For a bounded synthetic probe, set `JTV_SYNTHETIC_HEX` to 1–4096 bytes in
hexadecimal. This replaces the normal plan with one fresh run and suppresses
raw reply details. The model rejects the first simulated flash program or
erase and stops; it runs one CPU instruction at a time so the stop is
reported at that boundary. This guards the modeled flash only, not other
memory, and is not a hardware safeguard. Optionally set
`JTV_OBSERVE_RANGES` to up to 16 comma-separated `P:start:count`,
`X:start:count`, or `Y:start:count` ranges, with hexadecimal word addresses
and counts of 1–4096. The notes report each mapped range's hash or mark it
unavailable. A mapped range may contain synthetic initialization; observation
does not prove its contents were accessed by the handler. Outputs remain
subject to the private evidence and non-overwrite rules below.

For the bounded later-check experiment, set `JTV_REGION_FILE` to an existing
regular file under the main checkout's ignored `analysis/`, and also set
`JTV_SYNTHETIC_HEX`. The file must contain 1–262,144 bytes, no more than the
largest pinned region. The harness packs each three consecutive bytes into a
24-bit word in little-endian order, zero-padding the last short word, and maps
them into a separate `Y:0x030000` window. This packing is an experimental
input convention, not evidence of the original DMA transfer. The low Y mapping
is unchanged and addresses between the two windows remain unmapped. The single-step run stops
on entry to `P:0x28B5`, before the check and the simulated flash guard.
`staged_region_bytes`, `low_staging_sha256` and `high_staging_sha256` record
the input length and hashes of `Y:3` for four words and the mapped high window,
respectively. Hashes use the same three-byte little-endian word encoding,
including final padding. They are reported for any stop, so only
`later-check-entry` establishes that the entry was reached. The region bytes
remain private and are never placed in the output. This is **emulated** and
the original DMA address generation, transfer encoding and hardware timing
remain **unverified**.

`JTV_STREAM_INPUT=1` selects a single guarded type-0 stream built from
`JTV_REGION_FILE`; it cannot be combined with `JTV_SYNTHETIC_HEX`. The builder
uses the source-qualified prelude, bounded run encoding, 7-to-8 packing,
per-chunk sum and segment-sum trailer from [#506](https://github.com/guirossibrum/VariaxWorkbench/issues/506#issuecomment-7496395633).
The source trace in [#558](https://github.com/guirossibrum/VariaxWorkbench/issues/558#issuecomment-7496882820) establishes that a two-byte run token can cross the `0x4000` chunk boundary: the value ends one chunk and the held count starts the next without rereading input. If the final run consumes the remaining raw bytes at that boundary, no next chunk opens and the held count is not sent. Synthetic tests cover this faithful original quirk and the rejected indivisible-pair alternative. The pinned region crosses this boundary once.
The logical sends are fed in byte order through the bounded receive ring. This
does not simulate host send timing, retries or waits. The synthetic-frame
4,096-byte cap and simulated persistent-write guard are unchanged. The
high-window callback counts reads and distinct written words without recording
their values; CPU and modeled-DMA writes are counted separately. Raw replies
and effects remain in the ignored private run directory, while the JSON keeps
hashes and bounded reply-class counts. All results are **emulated**, not
device evidence.

With the pinned 81,904-byte type-0 region and the source-qualified boundary rule, the stream run consumed all input and stopped before the later check at `P:0x28B5`, after 25,176,112 cycles. It emitted six eight-byte `0x7F` replies; their meaning is **unverified**, and there was no `0x71`, `0x66`, `0x73` or `0x6E`. There were no simulated flash program bytes. The low four-word hash was `15ec7bf0b50732b49f8228e07d24365338f9e3ab994b00af08e5a3bffe55fd8b`; the high-window hash was `d07d5a2cc7fb49d7ba112c4a8f5deb7c4e7a02d8d875cafee972f24bc6a94676`. The callback observed 95,575 CPU writes to all 27,302 mapped words and no modeled DMA writes; the resulting high hash differs from the seed. Execution stopped before the check, so its input and a correct firmware copy are not established. These counts and hashes describe the emulator only, not hardware or route acceptance.

Each run creates `analysis/jtv-506/runs/<nanoseconds>-<pid>/` on the main
checkout and writes one `{id}.txt` there. The directory create and each
effect file are exclusive, so a second run gets a new directory and leaves
the first files byte for byte. The JSON argument must be a path that does
not exist yet, and it must not sit inside `analysis/jtv-506/iter2/` or
`analysis/jtv-506/iter4/`. The harness writes that file once, after the
runs finish, by syncing a temporary file in the same directory and
hard-linking it into place. If the path already exists, including as a
symlink, the process stops before the first handler and leaves those bytes
unchanged. Pass a new JSON path to rerun. Do not pass
`research/jtv-223-handler-replies-ms.json`. The tracked file is the
summary catalog. Copy a validated new file over it only when replacing
that recording. A fresh run does not reproduce the historical first
fixture.

The load puts P, X and Y at the loader addresses and plants
`jsr 0x30D0` at `P:0x7F00`, then a self-branch. Each message starts at
that stub with `R7 = 0x3000`. The receive ring is `X:0x21E5` with indexes
`X:0x14CB` and `X:0x14CE`. The transmit ring is `X:0x25E5` with indexes
`X:0x14C9` and `X:0x14CD`. The harness refills and drains those rings
between 4,000-cycle slices, because a 1,024-byte receive ring cannot hold
the 6,572-byte upload and a 63-byte transmit ring cannot hold an 819-byte
read reply. `P:0x52EC` only strobes `Y:0xFFFFC3`. It does not move MIDI bytes.

## Peripheral model

The firmware programs the DSP56364 SHI: `X:0xFFFF90` HCKR, `X:0xFFFF91`
HCSR, `X:0xFFFF93` HTX, `X:0xFFFF94` HRX. In 8-bit mode the manual puts
the data byte in the high byte of HTX and HRX. Command immediates in this
image are loaded into the low byte. The harness takes the low byte when
bits 23–8 are clear and bits 23–16 otherwise. The planted flash bytes came
back unchanged, so that choice matches this firmware.

Two levels are inferred. `X:0xFFFFBD` bit 7 is held set because `P:0x255F`
waits for it. Chip select is bit 4 of `X:0xFFFF98`, active low, and the
pin starts high. Status reads return write-enable bit 1 and a clear WIP
bit, so the `P:0x259E` poll finishes on the first check. Erase covers
4,096 bytes. Page program and AAI write sequentially at the address the
firmware sends. A real part can wrap a page program at 256 bytes; none of
the completed stores used `0x02` for more than one byte.

The flash image is `0xFF`, then a synthetic pattern on slots 0 through 59
and on slot `0x7F`. The working program at `Y:0x1117` for `0x444` words
is `0x00A500` with the low byte equal to the word index. `Y:0x1105` through
`Y:0x1109` stay the image header `00 01 0C 07 05`.

## Opcode 0x21

Every completed `0x21` returned to the stub. The reply is `F0`, the five
header bytes, `0x21`, the slot byte, three low-nibble-first words for
start, end and the constant extent `0xCCC`, then 7-to-8 packed data, then
`F7`. An 819-byte window is 963 MIDI bytes. The seven-byte probe is 35
MIDI bytes. The extent word on the wire is `0C 0C 0C 00 00 00`.

The body reads `(end - start) + 1` flash bytes, inclusive, at byte offset
`0x040000 + (slot << 12) + start`. The host's word index is a byte offset
in this firmware. All eight transcript windows matched the planted pattern,
including the four selector-`0x7F` windows. Those reads used
`0x0BF000` through `0x0BFCCB`. `Y:0x1117` still held the seed afterward.
Selector `0x7F` is that flash slot on this path.

The checksum transcript asks for bytes `0xCC9` through `0xCCB`. The handler
read `0x040CC9`, `0x040CCA`, `0x040CCB` and packed them in that address
order. For the planted slot the bytes are `B9 B4 B7`, and the eight MIDI
data bytes are `39 34 37 00 00 00 00 70`. The high bits sit in the eighth
byte, bit 6 first.

After opcode `0x61` stored the seed buffer, the same three-byte read
returned `68 A1 BE`. That is the little-endian order of the checksum word
`0xBEA168` left at `Y:0x155A`. The MIDI data bytes are
`68 21 3E 00 00 00 00 30`. This is the on-wire order a host stores when it
treats the three-byte `0x21` reply as a little-endian checksum.

## Opcode 0x43 and opcode 0x61

`P:0x5604` sums `0x443` words at `Y:0x1117` and the caller stores the
24-bit sum at `Y:0x155A`. An independent sum of the seed, with word
`0x123` replaced by `0x123456`, is `0xD2C4D6`. The one-word `0x43`
transcript left `Y:0x123A = 0x123456` and `Y:0x155A = 0xD2C4D6`.

That one-word edit, and the other partial `0x43` transcripts, then entered
`P:0x5314` and did not reach `0x71`. On the unmodified emulator the run
reported unimplemented memory-switch mode and stopped at `P:0x2F85`. The
checksum word still holds the pre-apply sum. No `0x71` was queued. The
memory-switch rerun is below. Those four transcripts still do not finish
the apply.

The all-zero 6,572-byte upload did return. It stored checksum `0`, sent
`F0 00 01 0C 07 05 71 F7`, and issued no SPI transfer. An acknowledgement
from `0x43` is not a flash program.

Opcode `0x61` is the store. On slot 0, slot `0x0D` and slot `0x3B` the
SPI stream is write-enable, a one-byte page program of `0x00` at the slot
base, a status poll, write-disable, write-enable, a 4,096-byte erase at
the slot base, a status poll, write-disable, write-enable, then AAI of the
buffer. The erase addresses were `0x040000`, `0x04D000` and `0x07B000`.
The program count is 3,277: the single page-program byte plus
`0x444 * 3` little-endian payload bytes. The reply is the same eight-byte
`0x71`.

Before that program, `0x61` writes four words at buffer indexes
`0x2FF` through `0x302`: `0x000030`, `0x000032`, `0x000032`, `0x000033`.
Those are the four bytes opcode `0x1F` returns from the cold image. It
then stores the sum of the first `0x443` words at index `0x443`. The seed
buffer's sum becomes `0xBEA168`. An all-zero buffer's sum becomes
`0x0000C7`, which is `0x30 + 0x32 + 0x32 + 0x33`. The `0x21` read after
the seed store returns `68 A1 BE`, the little-endian bytes of `0xBEA168`.

Slot `0x3C` still replies `0x71`. It writes the same four version words
and does not erase, program, or replace the checksum word. Slot `0x3B`
does program. The static compare against 60 matches this pair.

## Opcodes 0x44 and 0x45

The dispatch has no compare for either opcode. The transcript
`F0 00 01 0C 07 05 44 7F F7` returns with an empty transmit ring and
leaves `7F F7` in the receive ring. The same shape with `0x45` does the
same. `0x45` is not on the `#505` transcripts; it is a same-shape probe.
There is no reply to invent.

## Transcripts besides the reads and stores

| Run | Result |
| --- | --- |
| `0x2A 01` | No transmit. `X:0x14CA` becomes 1. Emulated. |
| `0x18` selector 0 | `F0 00 01 0C 07 05 00 F7`. `Y:0x0757` is absent from the image, so the byte is 0. The opcode is not echoed. Emulated. |
| `C0 00 00` | No transmit. One `00` stays in the receive ring. `X:0x14C5` is absent and is 0, so channel 0 matches. Emulated. |
| `CF 0D 00` | No transmit. `0D 00` stays unread. Channel `0xF` does not match device id 0. Emulated. |
| `0x57` | 44-byte reply, the host's `0x2C`. Payload nibbles are 0 on the cold image. Emulated. |
| `0x56` | `0x71`. Also erases `0x004000` and programs 456 bytes there. The captured program head is `00`. The six `Y:0x0699` words stay 0. Emulated. |
| `0x1B 01` | 81-byte reply, the host's `0x51`. Selector echoed, payload nibbles 0. Emulated. |
| `0x37` word `0x80` | No transmit. `Y:0x113B` and `X:0x150B` become `0x000080`. That Y address is program word `0x024`. Emulated. |
| `0x37` word `0x0001FF` | Same two addresses become `0x0001FF`. Emulated. |
| `0x54` six `0x7FFFFF` words | No transmit. `Y:0x0699` through `Y:0x069E` become that word. Emulated. The words are the `#505` transcript, whose level encoding is still `#504`. |
| `0x54` six `0x4026E6` words | The same six addresses become `0x4026E6`. Emulated, same `#504` limit on the meaning of the word. |
| `0x7F` subtype `0x05` | No transmit. Program indexes `0x423` through `0x428` (`Y:0x153A` for six words) become `0x7FFFFF`. Emulated. |
| `0x43` header only | Budget stop at `P:0x311F` with no reply. The transcript does not include the 78 words. The handler was still waiting for input. Unverified as a completed write. |

## Catalog probes

These are the 2.23-only opcodes that the transcripts do not already send,
plus the direct-return opcodes `0x32` and `0x50`. The frame is
`F0 00 01 0C 07 05 <opcode> F7` except the two named probes. A budget or
a missing-byte stop means this frame does not complete the handler. It is
not a description of a longer message.

| Opcode | Stop | Transmit | Notes |
| --- | --- | --- | --- |
| `0x14` | budget at `P:0x3112` | none | Still waiting for a payload byte. Unverified. |
| `0x19` | budget at `P:0x3112` | 136 bytes, class `other` | Still a budget stop. Seventeen replies. Not a completed handler. Unverified. |
| `0x1A` | returned | `F0 00 01 0C 07 05 00 F7` | Request `F7` still in the receive ring. Emulated for this frame. |
| `0x1F` | returned | 16 bytes, class `other` | The payload is the image version. The fixture keeps the length and hash. Emulated. |
| `0x2D` alone | returned | none | The only following byte is `F7`, and it is consumed. |
| `0x2D 00` | returned | `F0 00 01 0C 07 05 2D 66 F7` | Probe, not a `#505` transcript. The saved seed word `0x00A543` differs from the sum `0xC135A3`, so the compare replies `0x66`. Request `F7` stays unread. Emulated. |
| `0x32` | returned | none | Request `F7` stays unread. Emulated direct return. |
| `0x3D` | budget at `P:0x311F` | none | Waiting for a further byte. Unverified. |
| `0x48` | returned | `F0 00 01 0C 07 05 48 00 F7` | The selector byte is 0. Emulated. |
| `0x50` | returned | none | Request `F7` stays unread. Emulated direct return. |
| `0x52` | returned | none | The short frame is consumed. No transmit. Emulated for this frame. |
| `0x55` | budget at `P:0x4AD5` | 136 bytes, class `other` | Still a budget stop. Seventeen replies. Not a completed handler. Unverified. |
| `0x5D` | budget at `P:0x311F` | none | Empty ring on the second nibble of the first six-nibble read. Program word 1 is already `0x100000`. Not a completed handler. Unverified. |
| `0x7B` | budget at `P:0x311F` | none | Waiting for a further byte. Unverified. |

## Memory switch

`P:0x5A` is `move #$21704d,x0`. It is the instruction after boot, not the
OMR write. Reset at `P:0` jumps to `P:0x15B8`, which is
`movec #$200085,omr` (MA, MC, MS, and bit 21). `P:0x15C0` jumps to
`P:0x5A`. `P:0x69` sets OMR bit 16 (XYS) and `P:0x6A` sets SEN. The handler
stub does not take that path. The harness sets MS, SEN, XYS, EP, and SZ
itself, so the handler sees that post-boot view while MA, MC, and bit 21
stay at reset.

With the patch, MS=1 shows P `$200`–`$4FF` from the P buffer and leaves
Y `$300`–`$5FF` on the Y buffer. MS=0 hides that P window and aliases it
onto Y `$300`–`$5FF`. X is not switched. The flag defaults off, so the
emulator's own suite keeps the flat map. The harness turns it on.

With SEN clear, the four partial `0x43` transcripts left the real `DO`
delay at `P:0x2F85`, overflowed the 16-deep hardware stack inside
`DO #$18` at `P:0x56FF`, and entered boot. That SEN-clear trace is
unchanged: at cycle 14,869 the interrupted PC is `P:0x5701`
(`div x1,a`), SP is `0x10`, and OMR is `0x0380`. The later `rts` at
`P:0x1DC5` pops a zero return address and boot spends the rest of the
200,000,000-cycle budget. Emulated. Not a completed apply.

## DMA channel 5

The apply wait is `P:0x548E`, `jclr #20,r1,$5487`. `P:0x548D` loads `r1`
from `Y:1`. In `P:0000`–`P:5800` the only `bset #20,y:$0001` is
`P:0x199B`, inside the DMA channel 5 interrupt. `P:0x0022` is
`jsr $18ba`. DSP56300FM Rev. 5 Table 2-2 puts DMA channel 5 at
`VBA:$22`, interrupt index 17.

The handler stub does not boot, so it never executes the setup. The
harness seeds the post-boot registers, as it already seeds OMR, EP, and
SZ. Static immediates:

| Write | Address | Value |
| --- | --- | --- |
| `P:0x187A` | `X:$FFFFDB` DSR5 | `$FFFFAB` |
| `P:0x1887` | `X:$FFFFDA` DDR5 | `$001E60` |
| `P:0x1893` | `X:$FFFFD9` DCO5 | `$00001F` |
| `P:0x189D` | `X:$FFFFD8` DCR5 | `$4C5AC0` |
| `P:0x1803`, after that call returns | DCR5 bit 23 | DE set, so DCR5 is `$CC5AC0` |
| `P:0x17F8`–`P:0x17F9` | `X:$FFFFFF` IPRC bits 23:22 | `01`, DMA5 at IPL 0 |

Table 11-3 names those addresses. Figure 10-5 and Table 10-5 decode
`$4C5AC0` as DIE set, DE clear, DTM `001` (request-triggered word
transfer, DE cleared when the block ends), and DRS `01011`. The
`bset` at `P:0x1803` is the rising DE. Figure 2-2 and Table 2-4 map
IPRC `01` to IPL 0. Table 10-10 and section 10.5.3.7: DTD is set when
the block ends and cleared when software sets DE. Reset leaves every
DTD bit set.

The default DRS list names encodings `00000` through `01010` and says
the rest belong to the device manual. DRS `01011` is not named here.
The model does not invent IRQA–IRQD, a transfer-done source, or MDRQ0.
An encoding past that list is treated as a request every 50,000
emulator cycles. That period is an inference. DMA address generation,
the copied words, and the three-cycle DTD-clear delay are not modeled.
The service point sets DTD5, clears DE, and posts interrupt 17 when
DIE is set and IPRC enables the channel. The real ISR at `P:0x18BA`
then runs.

`X:$FFFF84` is inside the reserved on-chip window `$FFFF80`–`$FFFFD7`
(section 11.1.2). The family manual does not name it. The ISR samples
it twice and divides the delta by `$182` at `P:0x00AC`. That routine is
an integer quotient: delta `$BF7E` yields `$7F`, and `P:0x1998`
compares the quotient with `$7F`. Each read of `X:$FFFF84` adds
`$10000` in this model, so the quotient is `$A9` and the firmware's own
`bset` runs. The step is an inference, not a measured timer rate. The
harness does not write `Y:1` bit 20 itself.

On `one-word-43` the run reads `X:$FFFF84` 722 times and `X:$FFFFF4`
722 times, and reads and writes `X:$FFFFD8` 1,083 times. Emulated.

With that source, the four partial `0x43` transcripts and the
host-rendered program return reply class `ack-71` (8 bytes, SHA-256
`e0f4ccad280478ee76f3058cf16d2836c6e5706aef6fb1a78cf3bc761a7f45f7`).
None of them issues SPI or programs flash. P changed is 0. The public
rows do not list memory words. The private diff is the byte-for-byte
record.

| Run | Cycles | X | Y | Program-buffer SHA-256 |
| --- | --- | --- | --- | --- |
| `pitch-fx-43-six-zero` | 20,294,299 | 630 | 263 | `53c79c2bfb6df96c0b92c9d1261f3b13d3a33bc880e8fa7cab6342cc311461a7` |
| `alt-tuning-43-six-zero` | 20,294,299 | 630 | 263 | `5ecba7b83d442e50d7c13182ec5ac6156db848b94ae8971c30ce0bec155b8ef7` |
| `pitch-fx-mix-43-twelve-zero` | 20,293,421 | 643 | 281 | `1dc9957f6da1d8b79382f498a1262b3f82b787c9d24dcfcb528c9a1a3fca20da` |
| `one-word-43` | 20,295,698 | 630 | 260 | `7efec41eaadeca375c85b48f76c6a96af3056735576c69ea8d3c4353441d7f38` |

Private-diff SHA-256, in that order:
`6d2dead3011f0408cf1377c238318d1ea9c2f6e68581b2a7e46c2d11c19608dd`,
`d7e853029fc99d9752c72d5747b7772a11897affa8df643173f375ed9c4e4104`,
`f45b8177f2ccaaee0e8cbb5e21251c20656a74ecfd8b72bbe0847c387588632a`,
`b18cb5e3145dfb685b351e1ad8deb01310b338d04239bf9b0bce96fc5f231942`.

The all-zero 6,572-byte `0x43` still returns the same `ack-71` reply,
stores checksum 0, and issues no SPI. Cycles are 594,937. It never sets
the underflow bit.

One host-rendered factory program was applied from a private 1,092-word
file. The step is `host-render-43-program0`. It returns the same
`ack-71` reply after 735,326 cycles and issues no SPI. The public row stores the
request hash
`a122c426569eb6b8af6106f374ae6f8c8569c7448440caf87a866d0c6507222f`, the
program-buffer hash
`885cbfdfd83b83c0dd3a7abad15a22783bdf4fd8f334c26882c83e3ba2139152`, the
private-diff hash
`f24bc52e9c0aba0936070c565130ac81c868301d755c372a4edb668a6702da89`, and
the changed-address counts P 0, X 1,445, Y 1,875. The word values are
not in the fixture. Emulated. Not a guitar read-back.

This catalog's stop, PC, cycle count, hashes, and counts match the
preserved full-catalog recording. A run of one id by itself can differ
in cycle count, because the interrupt is taken at JIT block boundaries
and the cache is warm only after the earlier steps. The fixture is the
full catalog in order.

Twenty-eight other rows match the previous SEN fixture on stop, PC,
cycles, reply, program-buffer hash, SPI, and flash. The read-21
windows, `global-string-write-56`, the `0x61` stores, `catalog-3d-twelve-zero`,
and `catalog-55-zero` keep the same reply, program hash, and flash
counts; their cycle counts rise by the interrupt cost. The one-byte
probes that already stopped on the budget still do. `catalog-probe-19`
and `catalog-probe-55` now send 136 bytes, class `other`, reply
SHA-256 `4365b017b30cba19a73ab51903133dd4940638c87cf702f85dbdf2954befd62e`,
before that stop. That is not a completed handler.

## Longer catalog frames

These are the same opcodes as the one-byte probes, with the payload the
handler reads. Counts are emulator cycles. Effects are measured after the
ring fill, so a later refill is an X change too.

| Run | Frame after the opcode | Stop | Transmit |
| --- | --- | --- | --- |
| `catalog-14-words` | words 0 and 1, then `F7` | returned, 4,003 | none |
| `catalog-19-selector0` | `00 00 F7` | returned, 4,001 | 21-byte `0x6E` frame below |
| `catalog-3d-twelve-zero` | selector 0, twelve zero words, `F7` | returned, 68,040 | 9 bytes, class `other` |
| `catalog-55-zero` | `00 F7` | returned, 1,425,370 | the same 21-byte `0x6E` frame |
| `catalog-5d-minimum` | two zero words, then `00 00 F7` | budget at `P:0x3164`, 20,002,351 | none |
| `catalog-7b-thirty-zero` | thirty zero words, then `F7` | returned, 20,013 | none |

`0x19` and `0x55` both send 21 bytes, class `other`, reply SHA-256
`de90a42250b67af8a457498f6cb1fe78690edd7afeb99aaf46d30641d99c4c4d`.
The public row does not copy that payload. `0x19` leaves one byte
pending in the receive ring. `0x55` leaves none. The effects hash
records the `0x55` stores. Emulated.

`0x14` returns with an empty transmit ring. Program word `0x42A`
(`Y:0x1541`) becomes 0 and word `0x42B` becomes 1. Emulated.

`0x3D` erases `0x004000` and programs 456 bytes of `0x00` there, which is
the same flash shape as opcode `0x56`, and transmits the 9-byte reply
above (class `other`, SHA-256
`5e1d8dfdb051db9297285b5981b19a7e3415d43c3fa132f079fbc7e765a905a8`).
One request byte remains pending in the receive ring. Emulated for this zero payload.

`catalog-5d-minimum` ends at `P:0x3164` with an empty reply, no SPI, and
no flash program. `rx_unconsumed` is 0, so the 22-byte request was
consumed. `P:0x3164` is the compare in `P:0x3160`. That read calls
`P:0x3112` and repeats while the ring is empty. `P:0x311F` returns
`0xFF` when `X:$14CB` equals `X:$14CE`. The fixture field `stop_stack`
is the on-chip SSH column at the stop. It does not include SSL or the
extension, and SC can differ from the occupied depth by one. For this
row the recorded returns include `P:0x31A4` and `P:0x3DE3`: the
six-nibble read at `P:0x319C`, called by `jsr $319C` at `P:0x3DE1`.
`LA` is `P:0x31AF` and `LC` is 4, so two of the six nibbles had finished.
`P:0x3A75` is still on that column, so the parser called at `P:0x3A74`
had not returned and `P:0x3A9A` had not run. Emulated. Regenerating the
catalog reproduces this column.

`P:0x359E` matches opcode `0x5D` and `P:0x35A1` calls `P:0x3A61`.
`P:0x3B0D` writes the immediate `0x100000` to `Y:$1118` and calls
`P:0x55F4`, which copies that word to `Y:1` and copies `Y:$137C` to
`Y:$020A`. The private effects hash
`93671148ddb0b80345b5697e17da454b52a770b613a6cf5d879a87208e311750`
records that store. The two `jsr $319C` calls consume the two zero
words, and `P:0x3A69` consumes the next `00`. Both counts are zero,
so the parser skips the packed stream and reaches the checksum read at
`P:0x3DE1`. The remaining `00` and `F7` are the first two nibbles of that
read. Static, and `stop_stack` matches that call chain. No `0x71` or
`0x73` is sent.

After the parser returns, `P:0x3A9A` is another `jsr $3160`. `P:0x3A9C`
discards that byte and `P:0x3A9E` compares the parser return with 1.
Return 1 selects `jsr $28B5` and immediate `0x71`. Any other return
selects immediate `0x73`. Static. No pinned 2.23 host transcript contains
an `0x5D` payload, so the packed stream and checksum word are absent from
the local evidence. The image writer and both reply bytes stay
unexecuted. Unverified as a completed handler.

The one-byte probe stops at `P:0x311F` in the same empty-ring read.
`stop_stack` records the return `P:0x3A65`, the first `jsr $319C`, with
`LC` at 5. The frame's terminator had been consumed. The same `Y:1` and
program-word write had already happened. Unverified as a completed handler.

`0x7B` returns through the matched-terminator path. `X:0x16FF` through
`X:0x171C` change. Those stores stay in the private effects file. The
public row keeps the changed-address counts and the effects hash. Emulated.

## What this does not settle

The owner has not read these replies on a guitar. Instant flash status,
the held `X:0xFFFFBD` bit, and the chip-select polarity are inferred.
Stack extension is implemented from DSP56300FM Rev. 5, with the two
inferences named above. The DMA done event uses the manual sections
named above. The unidentified DRS period and the `X:$FFFF84` step are
inferences. The partial `0x43` apply and the host-rendered program now
return `0x71` in the emulator and do not program flash. That result
does not establish a physical apply, DMA transfer or address behavior,
timing, or route acceptance. The model completes a whole block at the
service point. Word timing, address generation, and bus contention stay
unmodeled. Opcode `0x5D` stops on the empty receive ring above
and does not reach `P:0x28B5`. Physical page-wrap, flash faults, and
real time are outside this model.

## Editor transaction replay (#506)

`JTV_EDITOR_SEQUENCE=1` runs a synthetic all-zero 1,092-word `0x43`,
slot-zero `0x61`, the store checksum `0x21`, the four edit and four stored
`0x21` windows, then `0x44`.
It preserves the process-local flash and memory between returned handlers. It
requires the expected input-ring length after each step and stops otherwise. `JTV_PRIVATE_REPLY=1` preserves
reply bytes locally for a separate selected run. Reply files and memory effects
are written only beneath the ignored `analysis/jtv-506/runs/` directory; flash
contents are never saved. The emulator starts each handler with a fresh CPU;
it does not model host slice pacing or inter-message real time.

Emulated Tyler 2.23: the 6,572-byte `0x43` returned an eight-byte `0x71`
after 594,937 cycles; `0x61` returned the same reply after 408,336 cycles
and programmed 3,277 bytes to the in-memory flash. The first reply was
observed at cycles 590,934 and 408,336 respectively, sampled after up to
4,000-cycle execution slices. Both replies are `F0 00 01 0C 07 05 71 F7`.
The checksum returned 35 bytes in 8,005 cycles. Each window `0x21` returned
963 bytes in 340,294 cycles. `0x44` returned no bytes
in 4,002 cycles and left two bytes in the receive ring. Two further receiver
entry calls consumed those bytes, with no reply, in 4,003 and 4,001 cycles.
Then `0x1B 01` returned 81 bytes in 8,002 cycles with no remaining input. Full reply bytes and hashes are retained locally, not
published. The silent `0x44` does not establish whether a physical device behaves this
way; the host would wait for the model-read event rather than sending the next
request immediately.
Cycle counts depend on the inferred DMA and timer model; they are not elapsed
real time, proof of device acceptance, or evidence of physical safety.

## Why the emulated 0x44 is silent

The nine-byte input `F0 00 01 0C 07 05 44 7F F7` matches the #505
`RequestPresetForModels` edit-buffer request (Windows `FUN_0040c4c0`).
The `7F` byte is the program selector, not a count. There is no count field
or 512-byte chunking in this nine-byte request; it is one send with a
5,000 ms event wait. A normal 2.23 preset read instead uses four 21-byte
`0x21` windows because version `0x02230000` exceeds `0x0200006A`; model
reads use `0x44` regardless of version. Upload, store, checksum and read
requests preceding this probe are a synthetic sequence, not a claim that
the host always issues them before a model read.

In Tyler 2.23, SysEx parsing enters at `P:0x31B2`; family `07` and member
`05` reach the opcode comparisons beginning at `P:0x3230`. The indexed
41-opcode chain contains no `0x44` case and ends at `P:0x378B` (see
[dispatch index](../../research/jtv-223-dispatch.json)). The emulator
returns without replying after reading the opcode, leaving `7F F7` in
the ring. The two explicit receiver-entry calls consume those bytes without
a reset or new input; the next `0x1B` produces an 81-byte reply with SHA-256
`7df1bba2880c225f8062135076280359a26f2fa2da4a49bc8332a166c6529a86`.
This is an emulated receiver sequence: each entry uses a freshly initialized
CPU, while RAM and flash persist. It does not reproduce the host's 5-second
timeout, boot loop, interrupt scheduling, or physical transport timing.
