# Tyler Variax 2.23 handler execution

This is layer 4 of [#506](https://github.com/guirossibrum/VariaxWorkbench/issues/506).
The DSP56300 emulator executed the firmware 2.23 handlers on the
[#505](https://github.com/guirossibrum/VariaxWorkbench/issues/505)
transcripts. The replies and memory effects are in
[research/jtv-223-handler-replies.json](../../research/jtv-223-handler-replies.json).
The memory-switch rerun is
[research/jtv-223-handler-replies-ms.json](../../research/jtv-223-handler-replies-ms.json).
The bytes there are synthetic. They are not factory presets and they are
not a dump of the firmware image. A run that would publish more than eight
loaded-image words omits its effects list. Other runs drop those words and
replace a non-seed old image word with the token `image`. `effects_sha256`
is the full private diff, which stays in the main checkout's ignored
`analysis/jtv-506/iter2/ms-effects/` and is not committed.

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
that same emulator commit. The patch is the DSP56364 SC=0 memory switch
and stack extension. Upstream is <https://github.com/xemu-project/dsp56300>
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
| `0x14` | budget at `P:0x3161` | none | Still waiting for a payload byte. Unverified. |
| `0x19` | budget at `P:0x4AD5` | none | Inside the idle routine. Unverified. |
| `0x1A` | returned | `F0 00 01 0C 07 05 00 F7` | Request `F7` still in the receive ring. Emulated for this frame. |
| `0x1F` | returned | `F0 00 01 0C 07 05 1F 30 32 32 33 00 00 00 00 F7` | Four image version bytes, then four zero bytes. Emulated. |
| `0x2D` alone | returned | none | The only following byte is `F7`, and it is consumed. |
| `0x2D 00` | returned | `F0 00 01 0C 07 05 2D 66 F7` | Probe, not a `#505` transcript. The saved seed word `0x00A543` differs from the sum `0xC135A3`, so the compare replies `0x66`. Request `F7` stays unread. Emulated. |
| `0x32` | returned | none | Request `F7` stays unread. Emulated direct return. |
| `0x3D` | budget at `P:0x3112` | none | Waiting for a further byte. Unverified. |
| `0x48` | returned | `F0 00 01 0C 07 05 48 00 F7` | The selector byte is 0. Emulated. |
| `0x50` | returned | none | Request `F7` stays unread. Emulated direct return. |
| `0x52` | returned | none | The short frame is consumed. No transmit. Emulated for this frame. |
| `0x55` | budget at `P:0x4ACF` | none | Idle. Unverified. |
| `0x5D` | budget at `P:0x3112` | none | Program word 1 became `0x100000` before the stop. That partial edit is not a completed handler. Unverified. |
| `0x7B` | budget at `P:0x3112` | none | Waiting for a further byte. Unverified. |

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

Forty-six of the original fifty runs still match the first fixture on
stop, PC, cycles, reply, program-buffer hash, SPI count, flash program
bytes, and `Y:0x155A`. With stack extension enabled, fifty-three of the
fifty-seven rows in the second fixture are unchanged from the SEN-clear
rerun, including those forty-six and the host-rendered program.

The other four are the partial `0x43` transcripts. With SEN clear they
left the real `DO` delay at `P:0x2F85`, overflowed the 16-deep hardware
stack inside `DO #$18` at `P:0x56FF`, and entered boot. That SEN-clear
trace is unchanged: at cycle 14,869 the interrupted PC is `P:0x5701`
(`div x1,a`), SP is `0x10`, and OMR is `0x0380`. The later `rts` at
`P:0x1DC5` pops a zero return address and boot spends the rest of the
200,000,000-cycle budget. Emulated. Not a completed apply.

With SEN, XYS, EP, and SZ set before the stub, those four do not enter
boot and do not touch SPI. Each consumes its request and then stalls,
empty reply, P changed 0, X changed 493:

| Run | Cycles | Y changed | `Y:0x155A` | Program-buffer SHA-256 |
| --- | --- | --- | --- | --- |
| `pitch-fx-43-six-zero` | 20,103,186 | 208 | `98B1CD` | `b7bfdf9344ca4f067def1b5ba1a745a3838e6a97d7e3e2925c474a12142ff9ed` |
| `alt-tuning-43-six-zero` | 20,103,186 | 208 | `98B515` | `c8576ded64591c130e472363a4c7d9650067ac18c59108fdd3852b835821e7c7` |
| `pitch-fx-mix-43-twelve-zero` | 20,106,312 | 214 | `94CC4A` | `e6842e8c45a2038ebf831ea82c61d96197fa401de7fb54ebb40abacd9fb9790b` |
| `one-word-43` | 20,100,581 | 203 | `AE22FF` | `51398b0c272823319bd6a2fa085801b7f148d9bcc9a8645e80b47fa0181e16d8` |

The recorded PC is `P:0x548D`. That is inside the same wait as the
host-rendered program. `jclr #20,r1` targets `P:0x5487`, and a 4,000-cycle
slice ends on whichever instruction of that wait it lands on. `Y:0x0757`
is 0. There is no `0x71` reply. Emulated. Not a completed apply.

The all-zero 6,572-byte `0x43` still returns `F0 00 01 0C 07 05 71 F7`,
stores checksum 0, and issues no SPI. It never sets the underflow bit.

One host-rendered factory program was applied from a private 1,092-word
file. The step is `host-render-43-program0`. It still stalls at `P:0x5487`
after 814,679 cycles. That address is the target of `jclr #20,r1` in the
same wait. There is no reply and
no SPI. The public row stores the request hash
`a122c426569eb6b8af6106f374ae6f8c8569c7448440caf87a866d0c6507222f`, the
program-buffer hash
`24dab299b0e23e4cc43ceaf2b006f55aac8cfded1e4bec7e4bdfe38228674d66`, the
private-diff hash
`dfad6ee9e85ee1b4ac2a668b5742e97181a7d4c1b7c11c7aa07de5dd9be8d666`, and
the changed-address counts P 0, X 1,120, Y 1,796. The word values are
not in the fixture. The stall is emulated and unverified as a finished
apply.

## Longer catalog frames

These are the same opcodes as the one-byte probes, with the payload the
handler reads. Counts are emulator cycles. Effects are measured after the
ring fill, so a later refill is an X change too.

| Run | Frame after the opcode | Stop | Transmit |
| --- | --- | --- | --- |
| `catalog-14-words` | words 0 and 1, then `F7` | returned, 4,003 | none |
| `catalog-19-selector0` | `00 00 F7` | returned, 4,001 | 21-byte `0x6E` frame below |
| `catalog-3d-twelve-zero` | selector 0, twelve zero words, `F7` | returned, 64,039 | `F7 F0 00 01 0C 07 05 3D F7` |
| `catalog-55-zero` | `00 F7` | returned, 1,402,074 | the same 21-byte `0x6E` frame |
| `catalog-5d-minimum` | two zero words, then `00 00 F7` | budget at `P:0x3161`, 20,000,335 | none |
| `catalog-7b-thirty-zero` | thirty zero words, then `F7` | returned, 20,013 | none |

`0x19` and `0x55` both send
`F0 00 01 0C 07 05 6E 06 02 00 01 0C 07 00 05 00 30 32 32 33 F7`.
The last four data bytes are the ASCII version `0223`, the same bytes
`0x1F` returns. `0x19` leaves the request `F7` in the receive ring.
`0x55` consumes its `F7`. `Y:0x0860`, `Y:0x0DA9`, `Y:0x0DAA`, and
`Y:0x0DAC` become 1 on `0x55`. Emulated.

`0x14` returns with an empty transmit ring. Program word `0x42A`
(`Y:0x1541`) becomes 0 and word `0x42B` becomes 1. Emulated.

`0x3D` erases `0x004000` and programs 456 bytes of `0x00` there, which is
the same flash shape as opcode `0x56`, and transmits the nine-byte reply
above. One request `F7` stays in the receive ring. Emulated for this zero
payload.

`0x5D` never gets a non-`FF` byte to the flag read at `P:0x3A9A`, so it
waits at `P:0x3161`. `Y:1` and program word 1 become `0x100000`.
`Y:0x020A` becomes `0x00A565`. No `0x71` or `0x73` is sent. Unverified as
a completed handler.

`0x7B` returns through the matched-terminator path. `X:0x16FF` through
`X:0x171C` become 0. Those old words are loaded-image words, so the
fixture shows the token `image` instead. Emulated.

## What this does not settle

The owner has not read these replies on a guitar. Instant flash status,
the held `X:0xFFFFBD` bit, and the chip-select polarity are inferred.
Stack extension is implemented from DSP56300FM Rev. 5, with the two
inferences named above. The partial `0x43` apply is still unverified:
with SEN set, those four stall in the bit-20 wait instead of finishing,
and the host-rendered program still stalls there. Neither sends `0x71`.
Opcode `0x5D` still needs the flag byte its second read waits for.
Physical page-wrap, flash faults, and real time are outside this model.
