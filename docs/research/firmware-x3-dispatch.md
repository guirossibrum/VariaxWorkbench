# POD X3 and POD X3 Live firmware audit

Partial static audit for [#502](https://github.com/guirossibrum/VariaxWorkbench/issues/502).
The owner-fetched archives are `vendor/installers/tngbean.x3f`,
`vendor/installers/tnglive.x3f`, and `vendor/installers/tngRack_2.10.x3f`.
The Pro archive is indexed in [POD X3 Pro 2.10](#pod-x3-pro-210).
Firmware install stays out of scope. Nothing here was run on a device.

A claim is **static** when it is a byte, hash, instruction encoding, string
offset, or a sentence in a cited manual. It is **inferred** when it groups
those facts. It is **unverified** when it describes runtime behavior, a
checksum algorithm, a second CPU, or a handler address that this pass did
not recover. It is **emulated** when an in-process Unicorn run produced
the value with a substituted SRAM body, a forced gate word, or a zero
page. It is **executed** when an in-process Unicorn run produced the
value without those substitutions. The SRAM bodies in an emulated run
are stubs, and each stub is labeled. Exact host bytes are **static**
only where the GearBox catalog records them.

## Coverage of this pass

Iteration 1 rebuilt the container, the ARM copies, the model-name records,
and a pinned set of UI phrases. Iteration 2 adds the image-block word-sum,
the 0x800-byte tone records, the model crosswalk, and the GearBox 3.72
property buffers. Iteration 3 follows property class `0x90000` through the
macOS Line6Audio kext and the 32-bit Windows `L6PODX3LV.sys` to the bulk
transfer, and reads the GearBox `*.x3m` save. It still does not have an ARM
address for identity, edit-buffer read or send, stored-preset read or store,
setups, tuner, Dual Tone, Variax/VDI, or the live-only SysEx phrases. The
word-sum was recomputed over every block. A search of the live high copy
did not isolate the instructions that add those words, so those bytes were
not executed. Iteration 4 reads the live high copy in execution order.
The low halfword of each big-endian word is the Thumb instruction at the
lower address. The literal pools match an NXP LPC2220 system controller,
external-memory controller, and PL190 VIC, and the on-chip USB addresses
checked below occur zero times. The service manuals name that part and a
separate Cypress CY7C68013A. The IRQ path installs SRAM handler pointers.
The flash routine that writes external memory bank 2 does not read a
FIFO and does not reach a parser for the iteration 3 bulk frame. Identity,
edit-buffer read and send, store, and Dual Tone still have no ARM
address. The block word-sum instructions did not turn up. Unicorn ran
the four PLL-feed halfwords and did not run a checksum loop. Iteration 5
searches block `0x0d` and the local POD X3 driver files for an FX2 8051
image, and follows the flash copies into SRAM. Block `0x0d` is an `L6TD`
container. The 8051 image is not in these archives or those driver files.
The SRAM handler bodies are not the destination of the copies whose
arguments resolve. Identity, edit-buffer read and send, store, and Dual
Tone still have no ARM address. No 8051 code was executed. Iteration 6
indexes the owner-staged bean 1.21 archive beside bean 2.00 and Live 2.01.
Preset-bank payloads match bean 2.00. Bean 2.00 adds 12 model names.
The three images share one 40-entry opcode table. The read, both-tone,
one-tone, and slot arms are in flash. The receive pointer and the send
body remain SRAM trampolines. The 1.21 archive has no FX2 8051 image
and none of the six live SRAM handler addresses. Unicorn was not run.
Iteration 7 follows each named arm through the send trampoline. Reply
opcodes `0x01`, `0x03`, and `0x22` are stored in flash before that
trampoline. The trampoline body is still SRAM. Unicorn was not run.
Layer 4 of #509 runs those named arms in Unicorn 2.1.4 on bean 2.00
and live 2.01. The SRAM bodies stay stubs, the gate word is forced,
and address 0 is a zero page, so those 17 rows are emulated. The
queued replies are in the section below. That run does not include
the word-sum. The POD X3 Pro 2.10 archive is a static index in the
later section. Its model-name set matches bean 2.00 and live 2.01.
The shared 40-entry table is absent from that image, so the fixture
was not started on it.

```sh
python3 scripts/map_x3_container.py --bean /path/to/tngbean.x3f \
  --live /path/to/tnglive.x3f --check research/x3-container.json
python3 scripts/map_x3_models.py --bean /path/to/tngbean.x3f \
  --live /path/to/tnglive.x3f --check research/x3-models.json
python3 scripts/map_x3_text.py --bean /path/to/tngbean.x3f \
  --live /path/to/tnglive.x3f --check research/x3-text.json
python3 scripts/map_x3_banks.py --bean /path/to/tngbean.x3f \
  --live /path/to/tnglive.x3f --check research/x3-banks.json
python3 scripts/map_x3_crosswalk.py --check research/x3-model-crosswalk.json
python3 scripts/map_x3_soc.py --bean /path/to/tngbean.x3f \
  --live /path/to/tnglive.x3f --check research/x3-soc.json
python3 scripts/map_x3_fx2.py --bean /path/to/tngbean.x3f \
  --live /path/to/tnglive.x3f --check research/x3-fx2.json
python3 scripts/map_x3_121.py --bean121 /path/to/tngbean_1.21.x3f \
  --bean /path/to/tngbean.x3f --live /path/to/tnglive.x3f \
  --check research/x3-121.json
python3 scripts/emulate_x3_handlers.py --bean /path/to/tngbean.x3f \
  --live /path/to/tnglive.x3f --check research/x3-handler-replies.json
python3 scripts/map_x3_pro.py --pro /path/to/tngRack_2.10.x3f \
  --bean /path/to/tngbean.x3f --live /path/to/tnglive.x3f \
  --check research/x3-pro.json
python3 scripts/emulate_x3_handlers.py --bean /path/to/tngbean.x3f \
  --live /path/to/tnglive.x3f --pro /path/to/tngRack_2.10.x3f \
  --check research/x3-handler-replies.json
```

`emulate_x3_handlers.py` imports Unicorn 2.1.4 from
[requirements-linux-x86_64.txt](../../research/requirements-linux-x86_64.txt).
It checks the archive SHA-256 values pinned by `map_x3_container.py`.
It prints the reply JSON with no `--check`. It does not write image bytes.
`--pro` counts the bean dispatcher signatures in the Pro image using the
ignored matcher file `analysis/x3-509/pro-matchers.json`. Those counts
are zero, so the command prints a skip line and does not start Unicorn
on that image. The reply JSON stays the bean 2.00 and live 2.01 fixture.
`map_x3_pro.py` is the separate Pro pin. It reads the same ignored
matcher file and does not change `research/x3-121.json` or
`research/x3-handler-replies.json`.

The archive scripts pin the archive SHA-256 values and refuse a different
file. They print JSON with no `--check`. They do not write image bytes.
`map_x3_crosswalk.py` checks the firmware ids and the PODxt `NAMES` strings.
It does not re-read the manuals.

## Container

Both files are a FORM/L6FF archive of the same shape as the compressed
PODxt and Variax images in [firmware-container.md](firmware-container.md):
format `0x00010000`, compression code 1, one 52-byte HEAD, one 16-byte
`dinf`, one zlib `data` chunk, a zero reserved HEAD tail, and an MD5 of
the uncompressed image in HEAD. **Static.** The MD5 is an integrity check
of that image. It is not an authenticity check. **Static** rule from the
container note, applied to these HEAD bytes.

| | `tngbean.x3f` | `tnglive.x3f` |
| --- | --- | --- |
| Archive bytes | 617,164 | 634,006 |
| Archive SHA-256 | `9b7dcb2c2561a36125a226d5c934ccbfe49c746dd982e0f38cc677427ac1d6c6` | `b884ec51b17adb9fa9eaa17cf54dc586daff788f7a8a6ecfa171607e0f12a2d4` |
| HEAD product | `0x000C0000` | `0x000C0001` |
| HEAD version word | `0x02000000` | `0x02010000` |
| ASCII digits at image `0x40` | `0200` | `0201` |
| Uncompressed image | 3,245,404 bytes | 3,269,036 bytes |
| Image SHA-256 | `46034d3517ed29388fb94dd09a2ab5be11fee8af7830e6196f0efa628090a8a5` | `a301c747042116d9d44537639d0e5be73e3486b3de54ada3ce5c952707b86712` |
| HEAD MD5 | `98d4144a8769e307d3fe718e1942377e` | `6a94beccfcd40ad5a0d2108d9c66ee36` |
| Region | type 0, the whole image | type 0, the whole image |

**Inferred** names: the bean archive is the desktop POD X3, and the live
archive is POD X3 Live. The HEAD words do not spell those names. The file
names are `tngbean` and `tnglive`. The editor map assigns L6 id
`0x000C0000` to POD X3, `0x000C0001` to POD X3 Live, and `0x000C0002` to
POD X3 Pro ([line6-editor-map.md](../reference/line6-editor-map.md)). These HEAD product
words are the first two of those ids. Workbench HD's device table maps USB
`0x414B` to id `0xC0001` under the symbol `kDevName_TNGLive`
([workbench-hd-inventory.md](../reference/workbench-hd-inventory.md)). The MIDI CC
reference calls the desktop unit the Bean. GearBox 3.72's ASIO driver
strings, cited below, use "POD X3", "POD X3 Live", and "POD X3 Pro" as
three names. The local archive `tngRack_2.10.x3f` has HEAD product
`0x000C0002` and version word `0x02100000`. [POD X3 Pro 2.10](#pod-x3-pro-210)
records that pin.

**Inferred** display versions 2.00 and 2.01: the ASCII field is the digits
`0200` or `0201`, and the version word's low 16 bits are clear, which is
the display rule in the container note. This pass does not say whether a
later public version exists.

The image begins with the four bytes `L6IA`. The next big-endian words
through file offset `0x48` are in the container index. Two of them are a
length pair: bean `0x0000C90F` at `0x28` and `0x0000C90B` at `0x44`; live
`0x0000D499` and `0x0000D495`. They differ by 4. **Static.** Read as byte
lengths they are smaller than the ARM copy and do not bound it. Read as
word counts, the word at `0x28` is the payload length of the block at file
`0x18`, and the word at `0x44` is the count in the next paragraph.

The word at `0x48` (bean `0x5FB7DC9E`, live `0x9BE7D813`) does not equal
any of these functions of the byte slice
`image[0x4C : 0x4C + word_at_0x44]`: the byte sum modulo `2^32`, zlib
CRC-32, the first big-endian word of MD5, or the sum of the aligned
little-endian or big-endian 32-bit words in that byte slice.
**Static** negative check, recorded in the container index. That slice is
`word_at_0x44` bytes long. The same word at `0x44` (bean `0x0000C90B`,
live `0x0000D495`), read as a count of big-endian words, is a different
span: `word_at_0x44` words starting at `0x4C`. Their sum modulo `2^32`
equals the word at `0x48` in both images. **Static**, recomputed by
`scripts/map_x3_banks.py`. The first four bytes at `0x2C` are the checksum
word of the block that starts at file `0x18` (bean `0xEFA2B276`, live
`0x6802B4EB`). The other eight bytes there stay unidentified.

## Processors

Each image contains two runs of five `0xE59FF018` words followed by a zero
word. That encoding is ARM `LDR PC, [PC, #0x18]`. **Static.** The runs are
the exception vectors. Bean's runs are at file `0x4C` and `0x324AC`. Live's
are at `0x4C` and `0x352D4`.

The first literal of each run is 0x48 bytes after the implied vector base:

| Copy | Bean file offset | Live file offset | Reset literal | Base consistent with that literal |
| --- | --- | --- | --- | --- |
| High | `0x4C` | `0x4C` | `0x80040048` | `0x80040000` |
| Low | `0x324AC` | `0x352D4` | `0x80004048` | `0x80004000` |

The base is **inferred**: it is the literal minus `0x48`, and the word at
vector+`0x48` is `0xE59FD028` (`LDR SP, [PC, #0x28]`). The two bases differ
by `0x0003C000`. Inside one image, that many aligned words differ by
exactly that delta (bean 262, live 283). **Static** count. Reading the two
spans as one program relocated to two bases is **inferred**. The low copy
uses the same stack literals as the high copy, so the stack addresses are
not relocated with the code. **Static.**

Bean stacks are `0x40007CE0` and `0x40007AE0`. Live stacks are `0x40007EA0`
and `0x40007CA0`. The live pair is `0x1C0` bytes higher. **Static.** Treating
them as SRAM stack pointers is **inferred**.

Reset sequence at the high base, from the encodings (LLVM 23.1.3 listings
are under the main checkout's ignored `analysis/decompiled/firmware/POD X3/`):

| Address | Encoding | Instruction |
| --- | --- | --- |
| `+0x00` .. `+0x10` | `0xE59FF018` | `LDR PC, [PC, #0x18]` |
| `+0x14` | `0x00000000` | unused vector slot |
| `+0x18` | `0xE51FFFF0` | `LDR PC, [PC, #-0xFF0]` |
| `+0x38` | `0xE10F0000` | `MRS R0, CPSR` (`llvm-objdump` prints this encoding as `apsr`) |
| `+0x3C` | `0xE3C0001F` | `BIC R0, R0, #31` |
| `+0x40` | `0xE3800012` | `ORR R0, R0, #0x12` |
| `+0x44` | `0xE121F000` | `MSR CPSR_c, R0` |
| `+0x48` | `0xE59FD028` | `LDR SP, [PC, #0x28]` |
| `+0x4C` | `0xE3C0001F` | `BIC R0, R0, #31` |
| `+0x50` | `0xE380001F` | `ORR R0, R0, #0x1F` |
| `+0x54` | `0xE121F000` | `MSR CPSR_c, R0` |
| `+0x58` | `0xE59FD01C` | `LDR SP, [PC, #0x1C]` |
| `+0x5C` | `0xE59F001C` | `LDR R0, [PC, #0x1C]` |
| `+0x60` | `0xE12FFF10` | `BX R0` (`llvm-objdump` prints `<unknown>`) |

The first mode write sets mode `0x12`. The second sets mode `0x1F`.
**Static** from the immediates. The branch target of `BX R0` is the literal
`0x800400DC` in the bean high copy, and the live high copy uses the same
literal. **Static.** At vector+`0xCC` both images contain `ADD R12, PC, #1`
(`0xE28FC001`) and `BX R12` (`0xE12FFF1C`). **Static.** That pair is the
ARM-to-Thumb interwork into `0x800400D5`. The word at `0x800400D4` is
`0x4D054C04`. **Static.** In this image the low halfword of each
big-endian word is the Thumb instruction at the lower address, so
`0x800400D4` executes `0x4C04` (`LDR R4, [PC, #0x10]`) and `0x800400D6`
executes `0x4D05` (`LDR R5`). A listing that prints `4d05` at
`0x800400D4`, including the archived `bean-thumb-entry.s`, takes the
high halfword first and is not the execution order. The execution-order
prefix is `LDR R4`, `LDR R5`, `LDR R6`, `LDR R7`, `MOV LR, R5`, `BX R4`.
**Static** from a `thumbv4t` listing of that window. The four pool words
are `0x80040095`, `0x800400F1`, `0x80040099`, and `0x80040109`, so the
first `BX` targets Thumb `0x80040094`. A later dispatcher at
`0x800400F8` loads `0x4000A4AD` and branches to SRAM `0x4000A4AC`. That
body is not in this image. **Static** pool words. The linear sweep then
enters a literal pool.

The live high-copy pool was read again from the uncompressed image. The
words at vector+`0x20` through vector+`0x34` are the addresses the `LDR PC`
slots load. Reset's literal is `0x80040048`. Undef's literal is
`0x80040074`, and the word at that address is `0xEAFFFFFE` (`B .`). The
SWI literal is `0x80040078` and the prefetch-abort literal is `0x8004007C`.
The words at those two addresses are `0x40007EA0` and `0x40007CA0`, the
stack constants the reset body loads. They are not branch targets. The
data-abort literal is `0x80040080`, and that word is `0x800400DC`, the
`BX` target already in the reset table. The instruction stored at
`0x800400DC` is the first instruction of that target, not a second handler.
**Static.**

The IRQ slot is `0xE51FFFF0` (`LDR PC, [PC, #-0xFF0]`). At vector+`0x18`
the executed PC is vector+`0x20`, so the load address on the high base is
`0x8003F030`. The byte strings `80 03 f0 30` and `ff ff f0 30` occur zero
times in the live image. `e5 1f ff f0` occurs twice, once in each ARM copy.
**Static.** The IRQ handler pointer is not an in-image literal.
**Unverified** whether the running CPU writes that slot outside this image.
The load address above is the one used when the instruction executes at
the high link address. The same encoding at ARM address `0x18` loads
`0xFFFFF030`. The init routine below writes 2 into the low two bits of
`MEMMAP`. The LPC21xx/LPC22xx manual UM10114 calls value 2 User RAM mode,
which fetches the vectors from SRAM. The default handler pointer that
init stores for that mode is the SRAM address in the next section.

The FIQ literal is `0x80040084`. The word there is `0x47702001`. The vector
enters in ARM state. The halfwords `0x4770` and `0x2001` are a Thumb
`BX LR` and `MOVS R0, #1` only after a state switch. This pass does not
treat that word as a handler.

The DSP56300 disassembler was not used. The vector encoding is ARM. A
second instruction set in the bytes after the two ARM copies was not
identified. **Unverified** whether any later span is DSP code.

UI text and model names are stored with the four bytes of each 32-bit word
reversed. The markers `L6IA` and `L6TH` are stored in file order.
**Static.**

## LPC2220 address map

The live high copy's init function is Thumb at `0x80049BA0`. It returns
through `BX R0` at `0x80049CB0`. **Static.** Its PC-relative loads, and
the offsets the following stores use, are the LPC21xx/LPC22xx map in
UM10114. The part name is **inferred**: the image does not contain the
bytes `LPC2220`, and NXP documents that part as little-endian. The
instruction words and these constants are stored big-endian, and the
Thumb packing above is BE-32. **Unverified** whether a board strap or
the dump's byte lanes produce that view. The address match uses the
big-endian word values either way.

| Pointer | Offsets written | Inferred UM10114 name |
| --- | --- | --- |
| `0xE01FC040` | `+0x40`, `+0x44`, `+0x48`, `+0x4C`, then `+0` | `MEMMAP`, with `PLLCON`, `PLLCFG`, `PLLSTAT`, `PLLFEED` |
| `0xE01FC0C4` | `+0x3C`, `+0` | `PCONP`, and `VPBDIV` at `0xE01FC100` |
| `0xFFE00000` | `+0`, `+8`, `+0xC` | `BCFG0`, `BCFG2`, `BCFG3` |
| `0xE002C000` | `+0`, `+4`, `+0x14` | `PINSEL0`, `PINSEL1`, `PINSEL2` |
| `0xE01FC1A0` | `+0` | `SCS` |
| `0x3FFFC000` | `+0`, `+0x20` | fast GPIO, `FIO0DIR` and `FIO1DIR` |
| `0xE0028028` | `+0`, `+0x10` | slow GPIO words `0xE0028028` and `0xE0028038` |
| `0xFFFFF00C` | `+0`, `+8`, `+0x10`, `+0x24`, `+0x28` | `VICIntSelect`, `VICIntEnClr`, `VICSoftIntClear`, `VICVectAddr`, `VICDefVectAddr` |
| `0xE0000000` | `+0`, `+4` | watchdog `WDMOD` and `WDTC` |

`0xFFE00000` is `BCFG0`, the external-memory bank configuration, not an
Ethernet or USB register. Bank 0 is `0x80000000`–`0x80FFFFFF`, which
contains the link address `0x80040000`. Bank 2 is `0x82000000`. SRAM is
`0x40000000`–`0x4000FFFF`, which contains both stack literals.
**Inferred** from that manual, applied to these constants.

The PLL sequence, with `R5` holding `0xE01FC040`, clears bits `0x60` of
`PLLCFG`, ORs `0x20`, clears the low five bits, ORs 2, sets `PLLCON` bit
0, stores `0xAA` then `0x55` at `PLLFEED`, waits until `PLLSTAT` bit 10,
sets `PLLCON` bit 1, and feeds `0xAA`/`0x55` again. **Static.** The four
feed halfwords at `0x80049BD0` are `0x20AA`, `0x64E8`, `0x2155`, `0x64E9`
(`MOVS R0, #0xAA`; `STR [R5, #0x4C]`; `MOVS R1, #0x55`; `STR [R5, #0x4C]`).
Unicorn 2.1.4, in-process, Thumb, little-endian, executed only those
eight bytes with `R5 = 0xE01FC040` and a write hook. The writes were
`0xAA` then `0x55` at `0xE01FC08C`. No device was opened and the image
was not executed. `scripts/map_x3_soc.py --unicorn` repeats that probe.

`VPBDIV` is set to 1 in its low two bits and `PCONP` is stored as
`0x800`. `BCFG0` is stored as `0x12001CE0`. `BCFG2` and `BCFG3` are
stored as `0x12000800`. Those configuration bitfields were not decoded.
`PINSEL0/1/2` are stored as `0x80025505`, `0x15400403`, and
`0x0FE149D4`. `SCS` is ORed with 1 and then with 2. The fast GPIO block
receives `0x01D60600` at offset 0 and `0x03800000` (`0xE0 << 18`) at
offset `0x20`. The slow GPIO words are cleared. **Static** stores.
`MEMMAP` is read, its low two bits are cleared, and 2 is written back.
**Static.** The copy that would place a whole vector table in SRAM was
not found. One call copies `0x3C` bytes from `0x80040014` to
`0x40000004` (`BL 0x800526EC` at `0x80049C70`). **Static** arguments.
That span starts at vector `+0x14`, so it is not a reset-vector install.

The VIC clear stores 0 at `VICVectAddr`, `0xFFFFFFFF` at `VICIntEnClr`
and `VICSoftIntClear`, and 0 at `VICIntSelect`. The word stored at
`VICDefVectAddr` is `0x40009B08`. **Static.** That is the default IRQ
handler pointer. Its body is not in this image. The watchdog constant
`0x057E3FFF` is stored at offset 4 of `0xE0000000`. **Static.**

Other execution-order Thumb literal loads in the live high copy use the
same family's blocks. Timer 1 addresses include `0xE0008000`,
`0xE0008004`, `0xE0008008`, `0xE000800C`, `0xE0008014`, `0xE0008018`,
`0xE000801C`, `0xE0008020`, `0xE0008024`, `0xE0008028`, `0xE000803C`,
and `0xE0008070`. Timer 0 uses `0xE0004000`, `0xE0004014`,
`0xE0004028`, `0xE000403C`, and `0xE0004070`.
**Static** loads. For the Timer 1 offsets, the UM10114 names are `IR`,
`TCR`, `TC`, `PR`, `MCR`, `MR0`–`MR3`, `CCR`, `EMR`, and `CTCR`.
Timer 0's five addresses are `IR`, `MCR`, `CCR`, `EMR`, and `CTCR`.
**Inferred** names. `0xFFFFF000` in that timer cluster is an AND mask, not a VIC
base. UART0 `0xE000C000`, UART1 `0xE0010000`, PWM `0xE0014004`,
`0xE0014018`, and `0xE001404C`, ADC `0xE0034000`, and SPI0 `0xE0020000`
are further loads. **Static.** The PWM and UART functions were not
walked instruction by instruction.

The following aligned big-endian words occur zero times in both images:
`0xFFE0C000`, `0xFFE0C200`, `0xFFE0C210`, `0xFFE0C218`, `0xFFE0C21C`
(LPC23xx USB), `0xE0090000`, `0xE0090010`, `0xE0090018` (LPC214x USB),
`0x7FD00000`, `0xFFE0CFF4`, `0xE01FC1C0`, `0xFFE08000`, `0xFFE04000`,
`0xE0018000` (LPC23xx PWM1), and `0xE001C000` (I2C). **Static.** An
LPC2220 has no on-chip USB device controller. **Inferred** from the
part identified above and from that count.

The POD X3 service manual's bean BOM, PCBA `50-02-0079`, lists part
`15-84-2220`, "IC MCU LPC2220 16/32 Bit ARM w/64K SRAM 10B ADC LQFP144",
reference U8, and part `15-68-6801`, "IC CONTROLLER USB 2.0 w/8052 MCU
CY7C68013A-56PVX". The live service manual lists the same two part
numbers, the LPC2220 at U28 and the CY7C68013A at U1. **Static** as
those manual rows. Naming them as the processor and the USB device
controller in this image is **inferred**. The bean tables disagree with
each other on the CY7C68013A reference designator, so that designator
is not used. The manuals' update steps tell the owner to check USB
Firmware and Flash Memory as separate versions. **Static** sentence.
The FX2's 8051 image is not this archive. **Inferred.** The bean BOM
also lists part `15-86-1369`, an ADSP-21369. This pass did not read the
image as SHARC code and did not copy SHARC addresses.

No execution-order Thumb literal load reads a pool word `0x82000000`.
Eighteen sites build that address with `MOVS Rd, #0x82` and `LSLS Rd, Rd,
#24`. Within the next eight halfwords each has a `STRH` through that
register and no `LDRH` through it. **Static**, counted by
`scripts/map_x3_soc.py`. The one function disassembled through its
epilogue is `0x8007188C`–`0x80071B0A`. `R5` is `0x82000000`. It stores
fifteen halfwords through `R5` and loads none. Its only flash `BL` is
`0x8007187E`, which passes `R1 = 1` and `R0 = 0x40004D00`. The routine
walks a `0x40`-byte caller buffer, translates bytes through an SRAM
table at `0x4000052C`, and keeps a struct at `0x4000062C`. **Static**
for those addresses, the `CMP R6, #0x40`, and the store/load counts.
The halfwords written to bank 2 are small command values combined with
the loop index or a table byte. The table is not in this image, so the
translated bytes are **unverified**. The routine has no halfword load
from bank 2, and it was not followed into a parser for the MTF record.
The MTF
length byte, the record markers `0x01` and `0x04`, and the property
dwords `04 00 0A 40` and `02 02 0A 40` still occur zero times, as
iteration 3 recorded.

The vectored-IRQ installer is Thumb at `0x800717F8`. It takes a source
number in `R0` and a handler pointer in `R1`, builds `1 << source`,
clears that source in `VICIntEnable` and `VICIntSelect`, and writes the
handler through the SRAM table at `0x40000498`. A non-zero handler is
stored with bit `0x20` set in the slot control word, and the source bit
is then set in `VICIntEnable`. **Static** for that flash body. The
flash table of `VICVectAddr0`–`15` and `VICVectCntl0`–`15`
(`0xFFFFF100`/`0xFFFFF200` through `0xFFFFF13C`/`0xFFFFF23C`) sits at
`0x800540D0` as data. **Static.** The halfword at `0x80053EAC` is the
low half of the pointer `0x40004AA0`. Read as a Thumb load it calculates
a pool inside that table. The neighboring words are `0x40004AB0` and
zeroes, so that halfword is table data. **Static.** The only
flash calls of the installer are `0x80074582` and `0x800746D8`. The
first passes source 5 and the pool word `0x4000CC74`. The second passes
source 5 and a null handler. **Static.** UM10114 numbers Timer 1 as VIC
source 5. **Inferred.** The handler body at `0x4000CC74` is not in this
image.

`0x800715CC` configures external interrupt 0–3. `R0` must be below 4.
The base is `0xE01FC148` (`EXTMODE`); offset 4 is `EXTPOLAR`. It then
calls `0x80071860`, whose pool word is `0x40009B2C`. **Static.** A scan
of the live high copy found no flash `BL` to `0x800715CC`. **Static.**
The two other trampolines next to the installer are `0x80071868` to
`0x40009B90` and `0x80071870` to `0x40009BD8`. The installer calls both.
**Static.** Their SRAM bodies were not recovered, so the path from the
vector table stops at these pointers. There is no endpoint FIFO read
and no filled buffer to follow into a parser.

The bean high copy has the same four PLL-feed halfwords at `0x80049980`,
and its pool there contains `0xE01FC040`, `0xFFE00000`, `0x3FFFC000`,
`0xFFFFF00C`, and `0xE01FC0C4`. Its word in the default-handler slot is
`0x40009904`, not `0x40009B08`. Its `BCFG` pool has an additional
`0x12001800`, and its pin and GPIO constants differ (`0x80055505`,
`0x03CE3C00`). **Static** pool words. The bean function was not
disassembled, so the matching stores are **inferred** from the live
function and this pool layout. `0x4000CC74` and `0x40009B08` occur zero
times in the bean image. The live timer-install site `0x80074582` is
past the bean high copy, whose file span ends at the second vector run
`0x324AC`. **Static.**

## What differs between the two images

The live image is 23,632 bytes longer. Each live ARM copy is 11,816 bytes
longer than the bean copy (`205,920` vs `217,736`). Twice that growth is
23,632. **Static.**

After both copies, the remaining span is 2,833,500 bytes in each image.
Those tails differ in 530 bytes: 14 aligned words are only the version
change `0x02000000` to `0x02010000`, and 228 other aligned words differ.
The first mismatch is at tail offset `0x80000`. **Static.** The model-name
records and the `L6TH` marker all move by the same 23,632 bytes, and the
kind, id, and name sequence is the same. **Static.**

Nine words in each copy-to-copy comparison are not the `0x0003C000`
relocation delta. One is the word at copy offset `0x8` (file `0x48` in
the high copy), which is the word-sum identified below, not a relocated
pointer. One interior bean word is `0x2C00E003` against
`0x2C01E003`. The rest sit in the last bytes of the copy, where the high
copy ends at the low copy's header and the low copy ends at the tail.
**Static** locations. The meaning of the interior word and of those tail
words is **unverified**.

The live image contains four phrases the bean image does not:
`SYSEX TONE SEND`, `SYSEX TONE RECEIVE`, `Bad SysEx Format`, and
`Receiving SysEx Patch`. Each occurs twice in the live image, once in each
ARM copy. **Static.**

## MIDI, SysEx, and the editor actions

### What the manuals say

*POD X3 Family Pilot's Handbook*, Advanced Guide Rev E (Line 6, document
40-00-0120). **Document text:**

- Dual Tone is two independent tone paths on POD X3, POD X3 Live, and
  POD X3 Pro. The guide describes pairs (two inputs), blends (one input,
  both tones), and alternating tones, and a Tone 2 lock so a preset recall
  can leave Tone 2 unchanged.
- The preset folders it lists are USER 128, LOGAIN 30, HIGAIN 30, FX HVY
  20, SONGS 40, ACOU 15, VOCAL 15, BASS 40, BLENDS 30, and DUAL 30. Those
  sizes add up to 378. The same section says the unit holds over 350
  presets and 128 user locations. Each preset stores Tone 1 and Tone 2,
  including separate names.
- POD X3 Live recalls the 128 user presets as banks 1–32 and switches A–D.
- The Variax jack is described on POD X3 Live and POD X3 Pro. The Inputs
  page assigns it to Tone 1, Tone 2, or both. Global Variax control can be
  enabled or disabled. The desktop unit's Inputs choices in that section
  are guitar and microphone.
- The System page shows a firmware version and a USB version. MIDI channel
  is a Live and Pro control: channels 1–16, or Omni for receive while
  transmit stays on channel 1.
- USB to a computer exposes eight record inputs: the main pair, Tone 1,
  Tone 2, and one mono sum for each tone's chosen inputs.
- Chapter 8 is the Line 6 Monkey firmware-update procedure. This audit
  does not restate it.

*MIDI Continuous Controller Reference*, Rev F, March 2010. **Document
text:** POD X3 Live and POD X3 Pro do not use USB for MIDI. The desktop
POD X3 Bean does not support MIDI. Program change 0–127 to POD X3 Live
recalls user presets 01A–32D. The SysEx layout in that book is the GearBox
and GuitarPort Online layout `F0 00 01 0C 08 … F7`. Family `0x08` is the
computer application in that table.

### What the images contain

The byte string `F0 00 01 0C` occurs zero times in either uncompressed
image. **Static.** The GearBox family byte from the MIDI book is therefore
not present as that header in these images.

The phrase index records file offsets after word-reversal. Phrases that
occur twice sit in both ARM copies. Phrases that occur once sit outside
that duplicated text. Shared phrases include `SWAP TONE 1/TONE 2`,
`RESET USER PRESETS`, `Please Update Variax`, `No User Bank Loaded`,
`No Models Loaded`, `LOAD SETTINGS TO TONE 1 ONLY`, `LOAD SETTINGS TO TONE
2 ONLY`, `Dual Tone Blends`, `Dual Tone Pairs`, `VARIAX 500/700`,
`VARIAX ACOUSTIC`, `This Is Tone 2`, `FX Loop - One Tone Only`, `Save To:`,
`MIDI CH`, `TUNER`, and `Using Line 6 Monkey`. **Static** locations.

`MIDI CH` and `TUNER` each occur once, in the data after the ARM copies.
The bean image still contains `MIDI CH` and `Please Update Variax`.
**Static.** Whether the desktop UI shows those rows is **unverified**. The
manual's "Bean has no MIDI" and "Variax jack on Live and Pro" statements
are the operator-facing description. They are not a substitute for a
traced branch.

One ARM copy contains 25 bean, and 31 live, occurrences of the byte pair
`28 F0`. That halfword is Thumb `CMP R0, #0xF0` when it executes as Thumb.
**Static** byte count. Which of those sites are real compares, and which
handlers they reach, is **unverified**.

### One real status compare, and the rows that stay open

Live Thumb `0x8007225A` (file `0x322A6`) begins `push {r4, r5, lr}` and
loads the byte at `[r4, #1]`. The same 16 bytes
`b530 7861 000d d341 2980 2800 78e0 29b0` occur at live file `0x6752E`
and at bean files `0x2F5FE` (VA `0x8006F5B2`) and `0x61A5E`. **Static.**
No big-endian pointer to `0x8007225A` or `0x8007225B` occurs in the live
image. **Static** negative.

From that push, `cmp r1, #0x80` is followed at once by `cmp r0, #0`, so
the `#0x80` flags are dead. `cmp r1, #0xb0` / `beq` and `cmp r1, #0xc0` /
`blo` both reach a branch before the next flag-setting instruction.
**Static** encodings. The `blo` target and the following `bhs`, which
still sees the carry from the `#0xc0` compare, both land at `0x80072290`,
which stores `0` to `[r4, #1]`. The `beq` target compares `#0xf0` and then
`movs`, so that compare is dead, and the next wide instruction is not a
normal return. Later compares with `#0xe0`, `#0xf0`, and `#0xf2` sit
after an unconditional branch and are not on this path. The listing is
`analysis/decompiled/firmware/POD X3/live-thumb-0x8007225a.s`. This is a
candidate MIDI status test on a struct byte. It is not a request or a
reply, and it is not tied to the operations below.

The next push, at `0x800722F2`, compares the incoming `r5` with `#0xf8`
and then loads `[r4, #1]`. On the path `r5 < 0xf8` and `r1 != 0` it
clears three struct bytes and compares `r5` with `#0xf0`. **Static** for
that path. It is not a recovered wire parser. A linear sweep that treats
every `28 F0` halfword as `CMP R0, #0xF0` is still not evidence.

GearBox's X3 bytes, below, were searched for as the big-endian constants
`0x400A0004`, `0x400A0002`, and `0x400A0202`. None of those byte strings
occur in either ARM copy. The first hits are in the data tail (live
`0x400A0004` at file `0x270014`). **Static.** `MOVW`/`MOVT` halfwords
`0xF244` and `0xF2C4`, which would materialize immediate `0x400A`, occur
zero times in the live high copy. **Static.** The host header is therefore
not an immediate in this image. No dispatch address was recovered for it.

| Operation | GearBox 3.72 host side | ARM address | PODxt 3.01 editor bytes, for comparison |
| --- | --- | --- | --- |
| Identity | USB PID `0x414A` / `0x414B` / `0x414C` returns product `0x000C0000` / `0x000C0001` / `0x000C0002` (`FUN_004bf090`, macOS `l6twx` `FUN_0002a286`). The X3 branch does not store `F0`. Session command dword `6` is `FUN_004bbb80`. | Not recovered | Universal identity is a different image. The PODxt table index is not the host opcode. |
| Edit-buffer read | Not found on the X3 branch. The `F0 00 01 0C 03 75 F7` builder is the PODxt path in `FUN_004b0d20`. | Not recovered | `03 75` |
| Edit-buffer send | Not found on the X3 branch. `FUN_004417e0` stores `03 74` for a `0xa8`-byte PODxt buffer. | Not recovered | `03 74` |
| Stored-preset read | `FUN_004aa540` sends 12 bytes whose first dword is `0x400a0002`, waits, and copies `0x1000` bytes back. `FUN_0051b710` passes the slot, `0` through `0x7f`. macOS `FUN_001913be`. | Not recovered | `03 73` |
| Stored-preset store | `FUN_0051c0a0` sends routing byte `0x27` with the slot, then one `0x800`-byte blob at index `0` and one at index `1` (`FUN_004aa700`, first dword `0x400a0202`, length `0x80c`, class `0x90000`). macOS `FUN_001890da`. | Not recovered | `03 71` |
| Setups | Not found. No X3 store of opcode `03 57`. | Not recovered | `03 57` |
| Tuner | Not found. The constant `7` in `FUN_00505a10` is a property-buffer field, not a named tuner opcode. | Not recovered | No tuner opcode in the PODxt editor-byte table |
| Dual Tone | Host indexes `0` and `1`. UI strings `Tone 1 Only` and `Tone 2 Only`. Each firmware tone record begins with its own 16-byte name. | Not recovered | PODxt 3.01 has no Dual Tone pair |
| Variax / VDI | Model ids `0x020b000c`, `0x020b000d`, `0x020b000e` and the C++ type `L6XTVariaxMIDISvcImpl`. No VDI opcode bytes. `FUN_0051aee0` exchanges 4 bytes at class `0x10007`; that class is not shown to be VDI. | Not recovered | `03 23`, `03 10`, `03 11` |
| Live SysEx tone send / receive | The four live-only phrases are in the live image. Neither image contains `F0 00 01 0C`. | Not recovered | Not an X3 opcode |

PODxt 3.01 equivalents are the editor bytes in
[firmware-podxt-dispatch.md](firmware-podxt-dispatch.md). Treating those
bytes as the SHARC table index is contradicted by owner hardware runs on
that other image. They are not X3 wire bytes. **Static** as a citation of
that note. The X3 host buffer is the `0x400a` property block. The driver
framing around that block is in the direct-USB section below. The firmware
address that consumes it is still **unverified**.

## Model names and banks

`L6TH` occurs once in each image (bean `0x25EA88`, live `0x2646D8`). The
word-reversed name that follows is `TNG Standard Model Set`. **Static.**
The marker is the first word of block `0x0c`'s payload. The 16 bytes
before it are that block's checksum word and the rest of the `0x24`-byte
header, not a second unidentified magic.

A model record is a big-endian id word, two small header words, a zero
word, a word-reversed kind tag (`Amp:`, `Preamp:`, `Mod:`, `Delay:`,
`Reverb:`, `Distortion:`, `Dynamics:`, `Wah:`, `Filter:`), padding, and a
word-reversed name. The catalog has 218 records. Bean and live carry the
same ids and names; live's file offsets are 23,632 higher. **Static.**

| Kind | Count | High halfword of the id |
| --- | ---: | --- |
| Amp | 107 | `0x0002` (79), `0x0003` (28) |
| Mod | 32 | `0x0203` |
| Filter | 18 | `0x020A` |
| Delay | 15 | `0x0202` |
| Reverb | 14 | `0x0204` |
| Distortion | 10 | `0x0205` |
| Dynamics | 8 | `0x0200` |
| Wah | 8 | `0x0206` |
| Preamp | 6 | `0x0004` |

Three amp names occur on two ids: `Line 6 Tube Preamp`, `1973 Hiway 100`,
and `1958 Tweed B-Man`. The id word is **static**. Splitting it into a
family halfword and a model number is **inferred** from that table. The
second and third header words are recorded and not named. Examples of the
stored names are `Line 6 Agro`, `Line 6 Insane`, `Standard Spring`, and
`King Spring`. The full list is `research/x3-models.json`.

### Tone records and the block checksum

From file `0x18` through the end of each image, the bytes are a chain of
blocks with no gap. **Static.** Each header is `0x24` bytes:

| Offset | Field |
| --- | --- |
| `+0x00` | block id |
| `+0x04` | version word, `0x02000000` or `0x02010000` |
| `+0x08` | `6` on these blocks, `7` on the duplicate bank `0x02`. Meaning **unverified** |
| `+0x0C` | constant `4` |
| `+0x10` | payload word count |
| `+0x14` | checksum |
| `+0x18`, `+0x1C` | differ between the two copies of bank `0x0e`. Not the checksum |
| `+0x20` | zero |
| `+0x24` | payload |

The checksum is the sum, modulo `2^32`, of the payload's big-endian
32-bit words. Both images have 15 blocks and every stored word matches
that sum, including the two ARM copies (ids `0` and `1`), every preset
bank, the `L6TH` block (id `0x0c`, 64 words), and the tail (id `0x0d`).
**Static**, recomputed by `scripts/map_x3_banks.py` into
`research/x3-banks.json`. There is no separate checksum inside an `0x800`
tone: no aligned word equals the sum of the other words for every tone.
**Static** negative from that script.

A tone record is `0x800` bytes. The first 16 bytes are the name, with each
32-bit word's bytes reversed, then NUL or spaces. **Static.** `Bright And
Clean` at bean `0x250A64` and `0x251264` are two such records, `0x800`
apart. The name's file offset modulo `0x800` is `0x570` because the bank
header ends on that alignment. The name is not at `+0x570` inside the
record.

GearBox's librarian copies each `0x800` blob and trims a 16-byte name at
the start of each blob (`FUN_0051b710`, offsets `+4` and `+0x804` of the
host record, which is the start of the copied buffer). **Static** in that
decompilation. That agrees with the image name being the first 16 bytes.

A preset is two consecutive tone records, `0x1000` bytes. **Inferred**
from the manual's "each preset stores Tone 1 and Tone 2, including
separate names," from GearBox writing index `0` then index `1`, and from bank `0x0e`
ending in the tone names `Tutorial1` and `This Is Tone 2`. The
unique banks hold 756 tone records, which is 378 pairs. That is the
Advanced Guide folder total quoted above. **Inferred** count match. Bank
`0x02` is a byte-identical second copy of bank `0x0e` (256 tones, checksum
`0x7D9A289C` on both images). **Static.** Which folder name belongs to
bank ids `0x03`–`0x0b` is **unverified**; the sizes are 30, 30, 20, 40,
30, 30, 15, 40, and 15 pairs.

| Bank id | Bean header | Live header | Tone records | First / last name |
| --- | --- | --- | ---: | --- |
| `0x0e` | `0x648d8` | `0x6a528` | 256 | Plexi Lead / This Is Tone 2 |
| `0x02` | `0xe48fc` | `0xea54c` | 256 | same names, same payload |
| `0x03` | `0x164920` | `0x16a570` | 60 | Bad / Z Surf |
| `0x04` | `0x182944` | `0x188594` | 60 | American Punk / Zoo Stories |
| `0x05` | `0x1a0968` | `0x1a65b8` | 40 | Analog Square / Warble-Matic |
| `0x06` | `0x1b498c` | `0x1ba5dc` | 80 | 5160 / Wheel in the Sky |
| `0x07` | `0x1dc9b0` | `0x1e2600` | 60 | Jazz Jazz-L / PushComesToShove |
| `0x08` | `0x1fa9d4` | `0x200624` | 60 | Jazz Clean / Darkside Voc |
| `0x09` | `0x2189f8` | `0x21e648` | 30 | Direct San Diego / Piezo Rock Strum |
| `0x0a` | `0x227a1c` | `0x22d66c` | 80 | 4x15 / Direct |
| `0x0b` | `0x24fa40` | `0x255690` | 30 | BoomBox Vox / Warm And Clean |

Preset payloads of those banks are byte-identical between bean and live.
**Static.** The `0x0c` payload matches too. The `0x0d` tail does not
(bean checksum `0x80B630FA`, live `0x84066191`).

The adding routine's instruction address was not isolated. Iteration 3
decoded every backward branch in the live high copy whose straight-line
body contains a 32-bit load and an add. The decoder accepts a synthetic
Thumb loop (`ldr`, `adds #4`, `adds` of that register, `subs #1`, `bne`)
and rejects the same loop when a later `adds` clobbers the length flags.
The live high copy produced no accepted loop. It also contains no ARM
`LDR Rd, [Rn], #4` and no Thumb-2 post-indexed `LDR.W Rd, [Rn], #4`.
The short Thumb windows that do add a loaded register are address
arithmetic. **Static** as a search of this image. `/usr/bin/qemu-armeb-static`
reports version 11.1.2, and Unicorn 2.1.4 in `.tools/python` can
construct an ARM big-endian machine. Neither ran a loop, because the
firmware instructions were not found. **Unverified** which instructions
compute the sum.

### Model crosswalk

`research/x3-model-crosswalk.json` has one row per firmware id.
`scripts/map_x3_crosswalk.py` checks those ids, names, and kinds against
`research/x3-models.json`, and checks a PODxt id only when
`crates/line6-devices/src/family/podxt/models.rs` has that id with the
same name up to case and apostrophes. MIDI CC values and gallery headings
are manual text. The script does not rebuild them.

`midi_cc` is the printed POD X3 model-table Value, not the controller
number. The controller number is in `midi_cc_source`. GearBox and PODxt
columns in the same MIDI PDF were not used. Of 218 ids, 206 have a POD X3
Value (198 with the printed name as stored, 8 with a hyphen, abbreviation,
or one-word spelling change labeled inferred) and 12 have none. The Model
Gallery has a heading for 216. `No Amp` (`0x00020000`) and `V Tron`
(`0x020a0025`) are absent from the gallery text. **Static** for those two
absences and for the heading `Line 6 Agro`, re-read in the Rev B gallery
extract. `Dynamic Dly` is the firmware name; the gallery heading is
`Dynamic Delay`. **Inferred** alignment. The other gallery rows are the
crosswalk's labeled matches.

Sixty PODxt `NAMES` entries match an X3 name by case and apostrophes only,
and each of those uses the same numeric id. The other 158 X3 ids have no
`podxt_id`. One hundred thirty-eight of those share the numeric id with a
different PODxt string, such as `Line 6 Bayou` beside `CC-L6 Bayou`. That
string was not recorded as a match. Compatibility of a stored X3 tone with
a PODxt tone is **unverified**.

### What is not an ARM program

Blocks `0` and `1` are the two ARM copies. The bytes after block `1` are
the preset banks, the `L6TH` block, and block `0x0d`. The live image
contains the vector word `0xE59FF018` ten times, five in each copy, and
the strings `ADSP`, `Blackfin`, `BF53`, `TMS320`, `DSP56`, `SHARC`,
`56300`, `Cortex`, `ARM9`, and `ARM7` zero times in both file order and
word-reversed order. **Static.** No second instruction set was identified
in that search. Block `0x0d` is the `L6TD` container in the next section.
Calling any part of it a DSP program is **unverified**.

### PODxt 3.01

[research/podxt-301-entry.json](../../research/podxt-301-entry.json) describes
a different image: product `0003000a`, version `03010000`, 1,048,576
bytes, and a SHARC program table. The X3 images are one type-0 region,
ARM, and about three times as long. The crosswalk above is a name and id
comparison. It is not a tone-format conversion.

## GearBox 3.72

Local decompile:
`analysis/decompiled/applications/GearBox 3.72/Windows/Native analyses/`.

The POD X3 driver directories `l6podx3-dll-pe-4291f0e234a4`,
`l6podx3lv-dll-pe-e7550d3c8cd7`, and `l6podx3pro-dll-pe-0fe5d787a196` each
contain 868 decompiled function files, the same count as
`l6podxt-dll-pe-df81a0647f16`. **Static** file count. The same skeleton is
**inferred**. `functions/0x10001760.c` in those three directories contains
the strings `ASIO POD X3`, `ASIO POD X3 Live`, and `ASIO POD X3 Pro`.
**Static.** Those directories are the USB audio drivers. A search of the
POD X3 driver sources for an editor message builder was not productive;
the strings that turned up are ASIO device names.

In `gearbox-3.72-win`:

| Location | Static string |
| --- | --- |
| `functions/0x51e340.c` and `0x51dda0.c` | `POD X3 Memory Files (*.x3m)` |
| `functions/0x51c560.c` | window class `TNGLIBRARY`, title `Hardware Memory Window` |
| `functions/0x51a740.c` | `Tone 1 Only` |
| `functions/0x426d00.c` | `POD X3 FX Loop`, `POD X3 VIBE`, `POD X3 2.0 Update Model Set` |

`functions/0x4254c0.c` mentions an "ack sysex" timeout and an empty edit
buffer, in a function that also names Variax. That string was not tied to
an X3 opcode. **Unverified** which product it serves.

The X3 librarian does not build `F0 00 01 0C` with family `0x0C`. Every
inspected `F0 00 01 0C` builder continues with family `0x03` and is the
PODxt path in the handler table above. Product ids `0x000C0000` through
`0x000C0002` take the other branch. **Static** in the Ghidra 12.2
pseudocode of `gearbox-3.72-win` and of macOS `gearbox-i386-40c6aee3d6e1`.
That pseudocode is not original source.

What the X3 branch stores is a property buffer. The first dword is
`0x400a0000` plus `(byte_length / 4) - 1`. The send class is `0x90000`.
Windows `FUN_004aae40` and macOS `FUN_00190bf2` build that pair. One
20-byte buffer is stored identically by Windows `FUN_00505a10` and macOS
`FUN_0003ac94`: dwords `0x400a0004`, `0x20000300`, `0`, `7`, and the
argument, length `0x14`. **Static.** Little-endian bytes:

```text
04 00 0A 40  00 03 00 20  00 00 00 00  07 00 00 00  AA AA AA AA
```

The low 16 bits of `0x400a0004` are the length count for 20 bytes, not an
opcode. `FUN_004a8f00` forwards `(0x90000, 1, pointer, length)` to a
vtable and does not add `F0` in the decompiled body. The driver then wraps
that buffer as described in the next section.

None of those host constants was found as an ARM handler, as the search
in the handler section records. The live-only phrases `SYSEX TONE SEND`,
`SYSEX TONE RECEIVE`, `Receiving SysEx Patch`, and `Bad SysEx Format`
remain the firmware-side evidence of a live SysEx tone path. The path's
request and reply bytes are **unverified**.

## Direct USB framing

GearBox reaches the X3 through driver property class `0x90000`. The
macOS kext and the 32-bit Windows driver wrap that property buffer and
submit the wrapper as bulk OUT, 64 bytes at a time. The endpoint address
is not an immediate in either driver. This is the framing a direct-USB
client has to send. It was read from the local driver binaries with
LLVM 23.1.3. No device was opened.

`F0 00 01 0C`, `04 00 0A 40`, and `02 02 0A 40` occur zero times in the
live firmware image. An aligned `00 00 0A 40` or `40 0A 00 00` occurs
zero times in the live high copy. **Static.**

One Thumb sequence in the live high copy does load a byte at offset 2
and branch on the values the driver stores there. At `0x80072f2a` the
halfwords are `LDRB R0, [R0, #2]`, `CMP R0, #1`, `BEQ 0x80072f68`,
`CMP R0, #4`, `BEQ 0x80072f68`. Each compare is followed by its branch.
**Static** encodings. The instructions at `0x80072f68` were not traced
to a request, a reply, or a side effect. Two nearby `LDRB` halfwords
are followed by compares with 1 and 4 only after another load has
replaced that register, or the compare with 4 has no branch. Those are
not this test. **Unverified** whether `0x80072f2a` is the receive path.

### Record layout

Both builders store the same header around the property buffer.

A buffer of `0xFC` bytes or fewer becomes one record. Byte 0 is the
length. Byte 2 is `0x01`. The property bytes are copied to offset 4.
**Static** in macOS `BuildL6MTFFromSPSI` at `0x361f8` (`cmpl $0xfc` at
`0x36204`, `movb %al, (%esi)` at `0x36211`, `movb $1, 2(%esi)` at
`0x36213`, `leal 4(%esi)` at `0x36225`) and in Windows `FUN_00076926`
at `0x76926` (`movb $1, 2(%ecx)` at `0x7693a`, `movb %al, (%ecx)` at
`0x76946`). The instructions in those two short paths do not store
byte 1 or byte 3. **Static.** What the device requires in those two
bytes is **unverified**.

A longer buffer starts with byte 0 = `0xFC`, byte 2 = `0x01`, and `0xFC`
property bytes at offset 4. Further records sit `0x100` bytes apart.
Their byte 2 is `0x04`, and their payload starts at offset 4 of that
record. **Static** in the macOS builder (`movb $4, 0x102(%esi)` at
`0x362af`, `leal 0x104(%esi)` at `0x362c1`, `leal 0x100(%esi)` at
`0x36279`) and in the Windows builder (`addl $0x100, %esi` at `0x76982`,
`movb $4, 2(%esi)` at `0x769ae`). A stored tone is `0x80c` bytes, so its
property buffer takes this long form. **Static** size from iteration 2,
applied to the `0xFC` test.

The property buffer itself is the `0x400a` block from the previous
section. On Windows the class `0x90000` branch pushes `(%esi)`, the
dispatcher buffer pointer, into this framer. **Static** at `0x24d01`.
Calling that pointer the GearBox `0x400a` bytes is **inferred**: class
`0x90000` is the branch that reaches the framer, and iteration 2 is
where GearBox fills that class.

### macOS Line6Audio

The i386 slice of `Line6Audio` from the GearBox 3.72 package is an
`MH_OBJECT`. `llvm-objdump -d` prints no instructions because `__text`
is typed data; `llvm-objdump -D` does. File offset of a symbol is the
virtual address plus `0x320`. **Static** for the `cmpl $0xfc` bytes.

`OnSendMessage` compares the class with `0x90000` at `0x3ed94` and
branches to `0x3efae`. That block ends in `calll *0xc183c`. The dword
at `0xc183c` is `0x479d8`, `L6DrvMsgHandler::RecieveL6SPSIMessage`.
**Static.** A null feature handler returns `0x80007000`. Otherwise the
function tails through vtable slot `0x7c` (`jmpl *%ecx` after
`movl 0x7c(%eax), %ecx` at `0x479eb`).

`L6FeatureHandlerPODX3Mac`'s vtable is the symbol
`__ZTV24L6FeatureHandlerPODX3Mac` at `0xc0580`. The constructor stores
that address, so slot `0x7c` is the dword at `0xc05fc`, which is
`0x36e26`. **Static.** That function is
`L6FeatureHandlerMTFSPSIGPI::SendL6SPSIMessage`, and its body jumps to
`BuildOutputFromL6SPSIAndSend` at `0x36da6`. That function calls
`BuildL6MTFFromSPSI` at `0x361f8` and then `calll *0xcc(%eax)`. Slot
`0xcc` of the same vtable is `0x37436`,
`L6FeatureHandlerPODX3Mac::SendDataToHardware`. **Static.**

`SendDataToHardware` loads the `bulkpipecomm` pointer at `this+0x21a8`.
A null pointer returns `0x80007000`. Otherwise it calls vtable slot
`0x4b8`. The `bulkpipecomm` vtable symbol is at `0xbff40`, and the
dword at `0xc03f8` is `0x3492c`, `bulkpipecomm::DoWrite`. **Static.**
The return value is compared with 1. A return of 1 becomes 0. Any other
return becomes `0x80007000` (`cmpl $1` at `0x37469`, then `sbbl`,
`notl`, and `andl $0x80007000`). **Static.**

`DoWrite` sends full chunks of `0x40` bytes (`movl $0x40, -0x38(%ebp)`
at `0x34adb`). The remainder is `length & 0x3f` (`andl $0x3f` at
`0x3494b`). **Static.**

`bulkpipecomm::Setup` at `0x34e32` asks `FindNextPipe` twice after
`SetAltSetting`. The first request bytes are type `2`, direction `1`
(`movb $2, -0xe(%ebp)` at `0x34ef8`, `movb $1, -0xd(%ebp)` at
`0x34efc`). The second are type `2`, direction `0` (`movb $2` at
`0x34f2b`, `movb $0` at `0x34f2f`). **Static.** In the IOUSB constants,
type 2 is bulk, direction 1 is IN, and direction 0 is OUT. That reading
of the immediates is **inferred** from those constants. The endpoint
number is not in `Setup`. The OUT pipe is the one `DoWrite` uses.
**Inferred** from the second request being direction 0 and from
`DoWrite` being the slot `SendDataToHardware` calls.

### Windows L6PODX3LV.sys

The 32-bit image is
`analysis/extracted/drivers/Line 6/Windows/pod-drivers-windows/Tools/Driver Archive/POD X3/L6PODX3LV.sys`.
`llvm-objdump -d --start-address` uses the same addresses as the Ghidra
tree `l6podx3lv-sys-pe-7a08e3476565`. **Static** for the instructions
below.

The dispatcher compares the class with `0x90000` at `0x24ca9` and
branches to `0x24cf6`. That block pushes the caller's length, pushes
`(%esi)`, loads the object at `edi+0x324`, and calls vtable slot `0x80`
(`calll *0x80(%eax)` at `0x24d07`). **Static.**

The vtable stored for that proxy is `0x837a8`. Its slot `0x80` is
`0x75636`. If `this+4` is 0, that function returns `0x80007000`.
Otherwise it jumps through slot `0x80` of the object at `this+4`.
**Static.** Two feature vtables, `0x82fb0` and `0x830c8`, store
`0x76cf8` at slot `0x80`. `0x76cf8` jumps to `0x76a1e`. That function
calls `0x76926` (the fragment builder) and then vtable slot `0xd0`.
**Static.** Slot `0xd0` of `0x82fb0` is `0x6b5f2`, which pushes the
pointer at `this+0x24ec` and calls `0x6f94e`. Slot `0xd0` of `0x830c8`
is `0x6bd00`, which pushes the pointer at `this+0x21c4` and calls the
same function. **Static.** Which of those two objects is installed for
POD X3 Live, and which code stores the pipe pointer, was not traced
again in this pass. **Unverified.**

`0x6f94e` shifts the length right by 6 (`shrl $6` at `0x6f9c9`) and
uses `0x40` for each full chunk (`movl $0x40` at `0x6f9dc`). The last
piece is `length & 0x3f` (`andl $0x3f` at `0x6f9e8`). A zero remainder
is skipped. **Static.** Each piece is handed to `0x7935c`, which writes
a transfer descriptor: the word at offset 0 is `0x48`, the word at
offset 2 is `9` (`movw` at `0x79393` and `0x7938c`). **Static.** Function
code 9 is `URB_FUNCTION_BULK_OR_INTERRUPT_TRANSFER` in the Windows
driver kit. That name for the immediate is **inferred**. The dword at
offset `0x14` is left 0 when the direction byte at the caller's
`[ebp+0x10]` is 0, which it is on the `0x6f94e` call (`pushl $0` at
`0x6fa5d`, and the builder's `je` at `0x7937d` skips the flag update).
**Static.** The pipe handle stored at offset `0x10` is loaded from the
object (`movl 0x8(%edx), %edx` at `0x79399`). It is not an endpoint
constant. **Static.**

The later [x64 host trace](../reference/x3-wire-transactions.md#64-bit-windows)
follows `L6PODX3LV64.sys` from the `0x90000` dispatch through framing,
chunking and the bulk transfer descriptor. Endpoint selection and MTF
header-byte semantics remain **unverified**.

## `*.x3m` tone files

GearBox 3.72 names this file `POD X3 Memory Files (*.x3m)`. The string
is at file `0x214748` in `GearBox.exe`. **Static.** Save is
`FUN_0051e340` at `0x51e340`. Open is `FUN_0051dda0` at `0x51dda0`.
No sample `*.x3m` is in the local tree. The layout below is the save
and open code, not a file that was round-tripped.

Save writes one 16-byte header and then one `0x1000`-byte record per
index while the index is below `0x80`. **Static** (`push $0x10` at
`0x51e7fb`, `push $0x1000` at `0x51e85f`, `cmpl $0x80` at `0x51e876`).
A finished loop is `0x10 + 0x80 * 0x1000 = 0x80010` bytes. **Static**
arithmetic. The listed write loop stores the header and the records.
It does not store a checksum word. **Static** for that listing.

The header is four host dwords, each byte-swapped, then written.
**Static** (the swap is the `shrl $0x10` / `shll $0x10` sequence at
`0x51e786` through `0x51e7db`).

| Dword | Host value | Usual on-disk bytes |
| --- | --- | --- |
| 0 | `0x58334d4d` (`movl` at `0x51e72d`) | `58 33 4D 4D` (`X3MM`) |
| 1 | product id, or `0x000c0000` when the device pointer is 0 (`movl $0xc0000` at `0x51e749`) | `00 0C 00 00`, `00 0C 00 01`, or `00 0C 00 02` |
| 2 | 0, or the 4 bytes from property class `0x10007` (`push $0x10007` at `0x51e766`) | those bytes, swapped, or zeros |
| 3 | 0 | `00 00 00 00` |

Open reads 16 bytes, swaps the four dwords, and requires the first to
be `0x58334d4d` (`cmpl` at `0x51dfdc`). It then requires bits 16–22 of
the product dword, masked with `0x7f`, to equal `0x0c` (`shrl`/`andb
$0x7f`/`cmpb $0xc` at `0x51dff3`). **Static.** `0x000c0000`,
`0x000c0001`, and `0x000c0002` pass. What the ignored bit is for is
**unverified**.

Each `0x1000` record is two `0x800` copies (`movl $0x200, %ecx` and
`rep movsl` at `0x51e82c` and `0x51e84b`). **Static.** The getter
`FUN_0051b140` returns host slot+4 for tone index 0 and host slot+`0x804`
for tone index 1 (`shll $0xb` and `leal 4(%edx,%ecx)` at `0x51b15f`).
It returns null when the slot index is at least `0x80`, the tone index
is at least 2, or the slot's first byte is 0. **Static.** The 4-byte
prefix is not in the file. The save loop does not test the getter for
null before the copy. **Static** in the save listing. Tone index 0 then
tone index 1 is the same order iteration 2 inferred as Tone 1 then
Tone 2. The file has no Tone 1 string. **Inferred** name.

The halves are the same size as a firmware tone record, and the name is
the first 16 bytes of each half. **Static** size and position. Save
does not byte-swap the tone. **Static.** A host buffer that still holds
a firmware record keeps that record's name encoding. Whether the host
buffer still holds those bytes at save time is **unverified**.

Open reads `0x1000` bytes (`movl $0x1000` at `0x51e004`) and looks at
the dword at offset `0x548` of that buffer. It compares the raw dword
with `0x30004` (`cmpl` at `0x51e04a`) and compares it again after the
same byte-swap (`cmpl` at `0x51e075`). **Static.** Every preset tone in
both firmware images has the bytes `00 03 00 04` at offset `0x548`:
1,012 tones in banks `0x02`–`0x0b` and `0x0e`, and zero mismatches.
**Static** count from `scripts/map_x3_banks.py` over the pinned
archives. A firmware-order half therefore takes the swapped branch.
**Static** composition of those bytes and the compare.

The swap is `FUN_0051d7b0`, called twice at `0x51e084` and `0x51e091`.
Ghidra 12.2's pseudocode, which is not
original source, byte-swaps the dwords at `0x20`, `0x38`, `0x3c`,
`0x58`, `0x5c`, `0x60`, and `0x64`, calls `FUN_0051c940` on `0x40` and
`0x48`, then swaps `0x1d` dwords from `0x68`. It then calls
`FUN_0051c9a0` on 13 bases: `0xe4`, `0x170`, `0x1fc`, `0x288`, `0x314`,
`0x3a0`, `0x42c`, `0x4b8`, `0x544`, `0x5d0`, `0x65c`, `0x6e8`, and
`0x774`. `FUN_0051c9a0` swaps the dwords at `+0` and `+4`, skips `+8`,
and swaps the dwords from `+0xc` through `+0x88`. **Static** in that
pseudocode. The marker at `0x548` is the second dword of the group at
`0x544`, so the fixer changes a firmware-order `00 03 00 04` into
`04 00 03 00` in the host buffer. **Inferred** from the group base and
the swap. Save writes the host buffer with no swap. A later save of a
file that was loaded through this path would store the swapped dwords.
That round trip was not executed. No `*.x3m` exists here to test it.

A failed magic test and a failed product test both jump to `0x51e0d3`
(`jne` at `0x51dfe9` and `0x51dffc`). **Static.** What that block reads
was not re-derived in this pass.

## FX2 image and the SRAM bodies

Iteration 5 looks for the CY7C68013A 8051 image, then for the bytes that
the iteration 4 pointers name in SRAM.

### Block `0x0d` is `L6TD`

Both payloads are 760,240 bytes and begin with the file-order bytes
`L6TD`. **Static.** `scripts/map_x3_fx2.py` checks that magic, the payload
SHA-256, and a count of 466 bytes that differ between bean and live. The
word-reversed payload contains the labels `VARIAX`, `TONE 1`, and
`MIDI CH`. **Static.** The surrounding bytes mix those labels with
small counts and offsets. **Inferred** that the payload is one directory
of labels and tables. A full division of that directory is **unverified**.
A `MOV DPTR,#0xE600`
encoding (`90 E6 00`) occurs zero times in the raw payload, the
word-reversed payload, and the half-swapped payload, in both images.
Byte pairs for VID `0x0E41` with PID `0x414A`, `0x414B`, or `0x414C`, in
either byte order, also occur zero times in those views. **Static.**
Block `0x0d` is not the FX2 8051 image.

The same two encodings occur zero times in the rest of either archive.
**Static.**

### Driver packages

The local driver trees have no `.hex`, `.bix`, `.ihx`, or `.iic` file.
The six `L6PODX3*.sys` files and six `l6podx3*.dll` files from
drivers 4.2.7.7, the matching GearBox 3.72 Windows copies, and the
GearBox 3.72 macOS `Line6Audio` binary contain zero `CY7C68013`,
`EZ-USB`, and `CPUCS` text, and zero of the VID/PID byte pairs above.
**Static** for that search. `l6podx3.inf` names the devices as the text
`USB\VID_0E41&PID_414A`, `PID_414B`, and `PID_414C`. That is the
installer's device id, not an 8051 image.

One `90 E6 00` triple in `Line6Audio` is the low three bytes of the
little-endian word `0x0000E690`, between `0x0000E694` and `0x0000E68C`.
One triple in the macOS Line 6 Monkey binary is the low three bytes of
`0x0B00E690` in a run of words whose third byte is `0x00`. **Static.**
Neither is an 8051 instruction stream. The macOS GearBox 3.72 binary
and both Line 6 Monkey binaries also contain the label `USB Firmware`
beside `Flash Memory` and, in GearBox, beside `PODxt USB Firmware`.
**Static.** Those strings are the update names. They are not a firmware
image. That GearBox binary has zero `90 E6 00` triples and zero of the
VID/PID byte pairs.

What loads the 8051 image is **unverified**. The service manuals call
USB Firmware a separate update from flash. This archive and these driver
files do not hold that image.

### Copies into SRAM

`0x800526EC` is a byte copy: destination in r0, source in r1, length in
r2. The same eight halfwords are at bean `0x8004FF94`. **Static.**

The live init call at `0x80049C70` copies `0x3C` bytes from `0x80040014`
to `0x40000004`. **Static.** That is the vector-window copy from
iteration 4. It ends before `0x40009B08`.

`0x80040088` walks a 12-byte table. Both images share the loop
halfwords. Live loads the table at `0x80053C50` and the limit
`0x80053C74`. Bean loads `0x800514F8` and `0x8005151C`. Each step loads
`[record]`, `[record+4]`, and `[record+8]`. When the second and third
words differ it calls the byte copy with r0 = word 1, r1 = word 2, and
r2 = word 0. When they match it fills word 1 with zero for word 0
bytes, through `0x80052708` (bean `0x8004FFB0`). **Static** for that
instruction trace. The three live records are in
`research/x3-fx2.json`. Read that way, the first byte count is
`0x40001074` and the first bean count is `0x00000FA5`. **Inferred**
register assignment. A count of `0x40001074` is not a fill of the 64 KB
SRAM. The address `0x80040088` and the Thumb form `0x80040089` occur
zero times as aligned words, and no Thumb `BL` in either high copy
targets the routine. Whether anything calls it is **unverified**.

The live call at `0x80051F62` copies 15 bytes from `0x8006F8B8` to
`0x40007746` when the call at `0x80051F50` returns zero. The next call,
`0x80051F70`, copies 4 bytes from `0x4000776C` to `0x40007758` on that
same path. **Static.** Neither range contains `0x40009B08`,
`0x40009B2C`, `0x40009B90`, `0x40009BD8`, `0x4000CC74`, or `0x4000A4AC`.

Those six addresses are still only pointers. In the live image,
`0x4000A4AC` occurs zero times and the Thumb form `0x4000A4AD` occurs
twice, once in each ARM copy. `0x40009B90` and `0x40009BD8` occur four
times: two trampolines in the high copy and the same pair in the other
ARM copy. `0x40009B08`, `0x40009B2C`, and `0x4000CC74` occur twice, once
in each ARM copy. **Static.** No Thumb instruction builds `0x40000000` with
`movs rd, #0x40` and `lsls rd, rd, #24`. **Static.** The other `BL` sites
of the byte copy leave at least one of r0, r1, and r2 in a register that
this pass did not reduce to a flash literal. They are not a pinned copy
of the handler bodies.

The bytes at `0x40009B08`, `0x40009B2C`, `0x40009B90`, `0x40009BD8`,
`0x4000CC74`, and `0x4000A4AC` are not in the image as the source of a
copy this pass could tie to those addresses. What writes them is
**unverified**.

Identity, edit-buffer read and send, store, and Dual Tone still end at
those pointers. No reply bytes or side effects were recovered. The host
operations stay in the iteration 3 table and in the #509 catalog.

## Bean 1.21 and the shared opcode table

The owner staged `vendor/installers/tngbean_1.21.x3f`.
`scripts/map_x3_121.py` checks that archive together with the bean 2.00
and live 2.01 archives, and compares the result with
`research/x3-121.json`. The bean 2.00 and Live 2.01 JSON files are separate pins.

### Container, blocks, and models

Archive SHA-256
`73be4a8d8889a535b8fb4177e3b2e8dacb88d3b472b43735bac21873102579b0`,
587,644 bytes. HEAD product `0x000C0000`, version word `0x01210000`,
ASCII `0121`. The image is 3,183,684 bytes, SHA-256
`6fb556dcf58c881c54d8600f2276ff63d075dd9ea3fa237876ae3b6da24dd531`.
**Static.** The L6IA word at file `0x48` equals the sum modulo 2^32 of
the big-endian words named by the word at `0x44`, starting at `0x4C`.
**Static.** The per-tone word-sum offset used for the 2.00 banks is
absent on this image. **Static.**

Two ARM copies. Vector runs at file `0x4C` and `0x2CC58`. Reset literals
`0x80040048` and `0x80004048`. Stack literals `0x40007CE0` and
`0x40007AE0`, the same pair as bean 2.00. **Static.** The first 78
execution halfwords match bean 2.00, through `0x8004009A`. The halfword
at `0x8004009C` differs because a `BL` immediate has changed. **Static.**

Block ids match bean 2.00: `0x0`, `0x1`, `0xe`, `0x2`, `0x3` through
`0xb`, `0xc`, `0xd`. Payloads for `0xe`, `0x2`, `0x3` through `0xb`,
and `0xc` have the same SHA-256 as bean 2.00. Tone counts are 256,
256, 60, 60, 40, 80, 60, 60, 30, 80, and 30. **Static.** Blocks `0x0`
and `0x1` are `0xB2FA` words each. Block `0x0d` is `0x2D650` words
(743,744 bytes) and starts with `L6TD`. Those three payloads differ
from bean 2.00. **Static.**

Model records: 206 in 1.21 and 218 in bean 2.00. Bean 2.00 adds twelve
names and the 1.21 set has no name that 2.00 lacks. **Static.**

| Kind | Id | Name |
| --- | --- | --- |
| Delay | `0x02020029` | Dynamic Dly |
| Filter | `0x020a0023` | Frequency Shifter |
| Filter | `0x020a0024` | Q Filter |
| Filter | `0x020a0025` | V Tron |
| Mod | `0x0203004e` | Pitch Vibrato |
| Mod | `0x0203004f` | Barberpole Phaser |
| Mod | `0x02030050` | Dimension |
| Mod | `0x02030051` | Pattern Tremolo |
| Mod | `0x02030052` | Script Phase |
| Mod | `0x02030053` | Voice Box |
| Mod | `0x02030054` | Octisynth |
| Mod | `0x02030055` | Vocoder |

Block `0x0c` is the 256-byte model-set header and matches, so these
twelve names are in `L6TD`. **Static.** A word-reversed string search,
minimum length 8 after the second ARM copy and minimum length 6 inside
the high copy, found no string that belongs to only one image and
contains `DUAL`, `VARIAX`, `VDI`, `TONE`, `MIDI`, `SYSEX`, `TUNER`, or
`SETUP`. **Static** for that search.

A push-heuristic split of each high copy, with `BL` immediates
normalized, gives 504 bodies on each side, 241 identical, and 369
shared after normalization. Forty rows from each remainder were
printed. Where those opening halfwords differ, the difference is the
pool constant at the end of a `bx` stub, or one `BL` immediate. The
printed pools are four bytes higher in 1.21. **Inferred** that the
remainder is pool drift. The 128 count is that hash remainder.

### One jump table in all three images

Each image has one halfword table of 40 entries, indexes `0x00`
through `0x27`. The offsets are the same bytes. **Static.**

| Image | `add pc` | `push` |
| --- | --- | --- |
| bean 2.00 | `0x80048C8A` | `0x80048C50` |
| live 2.01 | `0x80048F02` | `0x80048EC8` |
| bean 1.21 | `0x800487AA` | `0x80048770` |

The prologue halfwords match. **Static.** `push {r4-r7, lr}` and
`sub sp, #0x10` open the function. A `BL` calls the gate trampoline.
`cmp r0, #0` is consumed by the following `beq`, which skips the
unconditional branch to the epilogue, so a zero gate leaves. The next
`BL` calls the message trampoline. `ldr r1, [r0]` saves the first word
at `[sp]`. `adds r4, r0, #4` is the halfword `0x1D04` (bit 9 clear is
ADD), so r4 is the returned pointer plus 4. `ldr r0, [pc]` loads the
tone base. `movs r1, #0x80` and `lsls r1, r1, #4` make `0x800`, and
`adds r1, r0, r1` stores base plus `0x800` at `[sp, #0xC]`.
`ldr r6, [pc]` and `movs r5, #0` follow. `ldrb r1, [sp, #3]` takes the
table index from byte offset 3 of the saved word. `cmp r1, #0x27` is
consumed by `bls`, which skips the epilogue branch for indexes `0x00`
through `0x27`. `add r3, pc, #4`, `lsls r1, r1, #1`, `ldrh`, and
`add pc, r3` enter the table.

Tone base is `0x400010C8` in both bean images and `0x400011A0` in live.
r6 is `0x40006AC4` in both bean images and `0x40006C0C` in live.
**Static.**

On a little-endian ARM, byte offset 3 is bits 24–31. The #509 command
word has the opcode in that byte; the synthetic fixture uses `0x301`
as its explicit channel/counter input, not a universal librarian value.
**Inferred** that the table index is the host opcode. The buffer
pointer comes from SRAM, so the USB byte order was not observed in
flash.

The message trampoline is `ldr r3, [pc]; bx r3`. Bean `0x8004F580`,
pool `0x40008B35`. Bean 1.21 `0x8004F0A0`, the same pool. Live
`0x80051CD8`, pool `0x40008D35`. **Static.** The gate is
`ldr r0, [pc, #4]; ldr r0, [r0]; bx lr`, then halfword `0x46C0`, then
the pool. Bean `0x8004F658`, pool `0x40007544`. Bean 1.21
`0x8004F178`, the same pool. Live `0x80051DB0`, pool `0x40007700`.
**Static.** The send trampoline has the same `bx r3` shape. Bean
`0x8004FF40`, pool `0x4000A181`. Bean 1.21 `0x8004F9EC`, pool
`0x4000A185`. Live `0x80052698`, pool `0x4000A3FD`. **Static.** The
1.21 send site is `0x554` below the bean site, so the `0x4E0` shift of
the dispatcher arms does not place this trampoline. The three bodies
are in SRAM.

Active offsets. Unused indexes, including `0x22`, are `0x0282`, the
shared epilogue. Host reply opcode `0x22` has no arm.

| Index | Offset | #509 name |
| --- | --- | --- |
| `0x00` | `0x004E` | stored or current read |
| `0x02` | `0x0096` | both tones |
| `0x04` | `0x00E4` | one tone |
| `0x10` | `0x0126` | present, unnamed in the host catalog |
| `0x11` | `0x0152` | present, unnamed in the host catalog |
| `0x12` | `0x015A` | two values |
| `0x13` | `0x01AE` | boolean parameter |
| `0x14` | `0x0200` | parameter sentinel |
| `0x15` | `0x024E` | parameter full |
| `0x16` | `0x0256` | parameter table |
| `0x20` | `0x025E` | session command |
| `0x21` | `0x0266` | session query |
| `0x27` | `0x0270` | slot select before a store |

The offsets are the firmware table. The names are the #509 catalog.
Indexes `0x10` and `0x11` stay unnamed here.

Bean addresses below are `0x4E0` above the same 1.21 arm. The halfwords
cited for each arm match in all three images. **Static.**

**Read, index `0x00`.** Bean `0x80048CDC`. The arm loads the word at
r4 and copies the saved first word to `[sp, #8]`. It stores `0x01` at
byte offset 3 and `0x40` at byte offset 1 of that copy, then compares
the word at r4 with `0xFFFFFFFF`. The `cmp` is consumed by `bne`.
**Static.** The #509 reply keeps a message only when byte 1 is `0x40`,
and reply opcode `0x01` is the read completion in the top byte. Byte
offset 3 is that top byte on this ARM. **Inferred** that the two
stores build that reply header. The send body is in SRAM, so the bytes
that reach USB are **unverified**.

The `0xFFFFFFFF` path stores the tone base at `[sp, #4]` and falls
into two send calls. The other path calls bean `0x8004A544` (1.21
`0x8004A064`, live `0x8004A7AC`) and joins those calls when the return
is 1. That callee was not reduced. The first send is `movs r1, #1`
and `add r0, sp, #8`. The second is `lsls r1, r5, #4` and
`ldr r0, [sp, #4]`. The flash code set r5 to `0x40` and the flash
trampoline does not write r5. Whether the SRAM body preserves r5 is
**unverified**, so r1 becoming `0x400` is the shift in flash. The host
read completion counts `0x400` dwords. The unit of r1 was not
recovered. **Static** for the stores and the calls. The #509 current
read passes slot `0xFFFFFFFF`. **Inferred** that this compare is that
slot.

**Both tones, index `0x02`.** Bean `0x80048D24`. `adds r4, r4, #4`
makes r4 the returned pointer plus 8. The word loaded before that add
is compared with `0xFFFFFFFF`, and `bne` consumes the `cmp`. **Static.**
The equal path builds `0x1000` with `movs r2, #0x80` and `lsls r2, r2,
#5`, then `subs r2, r2, #4`, `ldr`, `str`, and `bne` back to the
`subs`. The `bne` consumes the `subs` flags. The copy is `0x1000`
bytes, downward, from r4 to the tone base. **Static.** Halfword
`0x1F12` is that `subs` (bit 9 set). The #509 both-tone send is opcode
`0x02`, one slot dword, and `0x1000` bytes. **Inferred** that this
copy is that payload. The equal path then calls bean `0x8004C448` and
`0x80046C68` (1.21 `0x8004BF68` and `0x80046788`, live `0x8004EBB0`
and `0x80046EF8`), adds `0x23` to r6, and stores the byte `1`. Bean
and 1.21 write `0x40006AE7`. Live writes `0x40006C2F`. **Static** for
the store. What the flag does, and what those two calls do, is
**unverified**.

The unequal path splits the word into its low half and its high half
and calls bean `0x8004A4C0` (1.21 `0x80049FE0`, live `0x8004A728`).
The callee begins `push {r4-r6, lr}`. It is reduced in the request
table below. It is not the bank-2 halfword writer. At bean
`0x80048D58` the return test is `cmp r0, #0` consumed by `beq`
(`0xD001`). A zero return takes `mvns` and r2 becomes `0xFFFFFFFF`.
A nonzero return leaves r2 at 0. Both paths then call bean
`0x8004833C` and `0x8004C400`. **Static.** The same six halfwords are
at the same offset in the live and 1.21 dispatchers.

**One tone, index `0x04`.** Bean `0x80048D72`. The same word is
compared with 0 and with 1. `beq` consumes the first compare and `bne`
consumes the second. **Static.** There is no Dual Tone index. The #509
wire distinction is tone index 0 and then tone index 1. **Inferred**
that these two compares are that distinction. `lsls r1, r7, #11`
scales the index by `0x800`, and `adds r1, r0, r1` (`0x1841`) adds the
tone base. The loop copies `0x800` bytes from the returned pointer
plus 8 to that address. `bne` consumes `subs` (`0x1F1B`). **Static.**
The #509 one-tone send is opcode `0x04`, an index dword, and `0x800`
bytes. **Inferred** that this copy is that payload. The index 0 and
index 1 path stores the same flag byte. Any other index sets r2 to
`0xFFFFFFFF` with `mvns` and still calls `0x8004833C` and `0x8004C400`.
**Static.**

**Slot select, index `0x27`.** Bean `0x80048EFE`. The arm loads
`0x400077D9` (live `0x40007999`), puts `2` in r2, and stores that byte
through the pool pointer. It adds `0x30` to r6, stores the word at r4
there, and stores r5 at r6 plus `0xC`. The prologue set r5 to 0 and
this arm does not write r5. **Static.** Bean and 1.21 write the word
at `0x40006AF4` and the zero at `0x40006B00`. Live writes `0x40006C3C`
and `0x40006C48`. The #509 store sends opcode `0x27` with the slot
before two one-tone sends. **Inferred** that this arm is that select.
The tone copies are the index `0x04` arm. The following `BL` targets
bean `0x80043EA0`, 1.21 `0x80043BD4`, and live `0x800440A8`. That
callee was not reduced.

### Identity, the six SRAM addresses, and FX2

The decoded arms do not load USB PID `0x414A`, `0x414B`, or `0x414C`.
The #509 identity map is that PID table, from product `0x000C0000` to
`0x000C0002`. An ARM identity handler was not found in this table.
Class `0x10007` is the host firmware query and has no index here.

The addresses `0x40009B08`, `0x40009B2C`, `0x40009B90`, `0x40009BD8`,
`0x4000CC74`, `0x4000A4AC`, and the Thumb form `0x4000A4AD` occur zero
times as aligned big-endian words in the 1.21 archive and in the 1.21
image. **Static.** The aligned literal `0x40009908` occurs twice, once
in each ARM copy. **Static.** These are pointers. The handler bytes
are not in the image.

`90 E6 00` occurs zero times in the raw, word-reversed, and
half-swapped views of the 1.21 archive and of the image. VID/PID byte
pairs for `0x0E41` with `0x414A`, `0x414B`, or `0x414C`, in either
order, occur zero times in those views. A device descriptor `12 01`
within 20 bytes of a VID pair occurs zero times. The EEPROM marks
`C2 41 0E` and `C0 41 0E` occur zero times. **Static.** The raw image
has three `MOV DPTR` encodings into `0xE400`–`0xE7FF`, at file
`0x2D5FD9`, `0x2E3A81`, and `0x2E9079`, inside the `L6TD` payload.
**Static.** That payload is not an 8051 image. No 8051 bytes were
disassembled or executed. The word-sum matched by recomputation, so
Unicorn was not run.

## Request, handler, and reply

Bean addresses. The same halfwords are in live 2.01 and bean 1.21 at
the addresses `scripts/map_x3_121.py` pins. The #509 request layouts
are the host catalog in
[x3-wire-transactions.md](../reference/x3-wire-transactions.md). The
firmware sees the buffer after the `0x400a` header: byte 3 of the
first word is the table index, and r4 is that word plus 4.
**Inferred** that this index is the host opcode, as iteration 6
recorded. The send trampoline is `ldr r3, [pc]; bx r3` to SRAM
`0x4000A181` (1.21 `0x4000A185`, live `0x4000A3FD`). Its body is not
in the image. A second trampoline eight bytes later goes to SRAM
`0x4000A0BD` (1.21 `0x4000A0C1`, live `0x4000A339`). Flash calls it
with r1 = `0x0A` and r2 = a count before the sends. **Static** for
those registers. The length unit inside SRAM was not executed.

| Request (#509) | Handler | Reads | Changes | Reply queued in flash |
| --- | --- | --- | --- | --- |
| `0x00`, 12 bytes: command, slot | `0x80048CDC` | slot dword at r4 | byte 3 = `0x01`, byte 1 = `0x40` on a copy of the command word. Slot `0xFFFFFFFF` selects the tone base. Any other slot calls SRAM `0x4000A39D` and continues only when that call returns 1 | setup r2 = `0x401`, then r1 = 1 for the header and r1 = r5 << 4. Flash set r5 to `0x40`. Preserving r5 makes the second r1 `0x400` |
| `0x02`, `0x100c` bytes: command, slot, `0x1000` payload | `0x80048D24` | slot dword, then payload at pointer+8 | slot `0xFFFFFFFF`: copy `0x1000` bytes to the tone base, call `0x8004C448` (SRAM `0x4000B255`) and `0x80046C68`, store flag byte 1. Any other slot: call `0x8004A4C0` | `0x8004833C`: byte 3 = `0x03`, byte 1 = `0x40`, setup r2 = 2, then two sends with r1 = 1. The equal-slot copy sends status 0 and does not call `0x8004A4C0`. The other path sends 0 after a nonzero return and `0xFFFFFFFF` after a zero return |
| `0x04`, `0x80c` bytes: command, index, `0x800` payload | `0x80048D72` | index dword | index 0 or 1: copy `0x800` bytes to tone base + index * `0x800`, then `0x8004C448`, `0x80046C68`, and the flag byte. Any other index skips the copy. This arm does not call `0x8004A4C0` | the same `0x03` reply. Status word 0 after a copy, `0xFFFFFFFF` when the index is rejected |
| `0x12`, 20 bytes: command plus three dwords | `0x80048DE8` | three dwords at r4 | runs only when byte `0x40000D19` is 0. Stores the first dword's low byte at `0x40000043` and searches 12 records of 8 bytes | no send trampoline in the walked body. The host does not wait |
| `0x13`, 20 bytes: command plus three dwords | `0x80048E3C` | three dwords at r4 | same gate byte, then `0x800467C8` | no send trampoline in the walked body |
| `0x14`, 20 bytes: command plus three dwords | `0x80048E8E` | three dwords at r4 | calls `0x800469E0` with r0 = 0. That call's reply builder is under `cmp r4, #1` consumed by `bne`, so this call skips it | no reply on the path this arm takes |
| `0x15`, 28 bytes: command plus five dwords | `0x80048EDC` calls `0x80048368` | dwords from the message pointer | stores a low byte at `0x40000043` and searches the same 12-record shape | no send trampoline in the walked body |
| `0x16`, 24 bytes: command plus four dwords | `0x80048EE4` calls `0x80048714` | message pointer in r0 | the walked body reaches the byte sender at `0x8004FED0` | that sender is not an `0x01` / `0x03` / `0x22` header |
| `0x20`, 20 bytes: command, flag, id, value | `0x80048EEC` calls `0x80048AC4` | id at r4+4, value at r4+8. Id 3 is one byte-table case | id 3 stores the value's low byte at `0x40000043` and calls `0x80043EA0` | no send trampoline in this function. The host does not wait on `0x20` |
| `0x21`, 12 bytes: command, query id | `0x80048EF4` calls `0x80048BB0` | one byte or halfword selected by the id, ids 0 through 8 | none of the nine cases store the request | byte 3 = `0x22`, byte 1 = `0x40`, setup r2 = 4, then four sends with r1 = 1: header, 0, the id, the loaded value |
| `0x27`, 12 bytes: command, slot | `0x80048EFE` | slot dword at r4 | byte 2 at `0x400077D9`, slot word at `0x40006AF4`, zero at `0x40006B00`, then `0x80043EA0` | no send. The host does not wait |
| index `0x10`, unnamed | `0x80048DB4` | first dword, then 16 bytes at r4+4 | copies those 16 bytes to tone base + dword * `0x800`, four iterations. `subs` is consumed by `bne` | no send trampoline in the arm |
| index `0x11`, unnamed | `0x80048DE0` calls `0x80048558` | message pointer | a callee reaches builder `0x800490F8` | that builder stores byte 3 = `0x11` and byte 1 = `0x40`, then four sends with r1 = 1. The host does not wake on `0x11` |

**Static** for every store and compare named in the table, and for the
flash calls whose targets are an address above. The `0x11` builder is
reached by a linear `BL` walk from `0x80048558`. That walk follows
every `BL`, including ones a compare can skip, so whether every path
queues opcode `0x11` is **unverified**. The builder's own byte stores
are **static**. The #509 names are the host catalog. The host keeps a reply only when byte
1 is `0x40`, and it wakes only for opcodes `0x01`, `0x03`, and `0x22`.
**Inferred** that the flash stores are those three replies. For `0x03`
the host turns a nonzero status dword into `0x80000000`. The firmware
sends 0 or `0xFFFFFFFF`. It does not store `0x80000000`. For `0x22`
the host keeps dword 0 and dword 2 of a three-dword reply. The four
flash sends are the header, a zero, the query id, and the value, so
dword 2 is the value. **Inferred** that r1 = 1 is one dword, because
the setup count is 2 for `0x03`, 4 for `0x22`, and `0x401` for the read
whose second send shifts `0x40` by 4. **Unverified** until the SRAM
body is recovered. Whether that body preserves r5 is still unverified,
so the read's second length is the flash shift.

Query ids, selected by the byte table at `0x80048BC8`. The base for
the `0x40006AC4` rows is the dispatcher's r6 literal. **Static.**

| Id | Load |
| --- | --- |
| 0 | byte at `0x40000D19` |
| 1 | byte at `0x40006ACD` |
| 2 | halfword at `0x40006AE8` |
| 3 | byte at `0x40000043` |
| 4 | byte at `0x40006AE5` |
| 5 | byte at `0x40006AC7` |
| 6 | byte at `0x40000D29` |
| 7 | byte at `0x40006AC4` |
| 8 | halfword at `0x400077BC` |

Id 3 reads the byte command id 3 writes. The #509 store sends command
3 with value 0 or 1 after the two one-tone sends, and the host also
queries id 3. **Inferred** that this byte is that value. No string in
the firmware names it.

Command ids 0 through 7 are the byte table at `0x80048B20`. Id 3 is
the store step. Ids 1 and 2 do not store the value in this function.
A second function at `0x80048F40` does store command id 1's low byte
at `0x40006ACD` and command id 2's low halfword at `0x40006AE8`, which
are query ids 1 and 2. Its only flash caller is `0x8004A1F2`, and that
call is taken only when the preceding call returns `0x0A` (`cmp`
consumed by `bne`). **Static.** That caller is not the opcode-table
arm. **Unverified** what produces the return value `0x0A`.

### The editor store, in flash order

The #509 store is opcode `0x27`, opcode `0x04` index 0, opcode `0x04`
index 1, then opcode `0x20` command id 3.

1. `0x27` stores the slot word and the byte 2, then calls `0x80043EA0`.
   It does not copy a tone and it does not call the send trampoline.
2. Each `0x04` copies `0x800` bytes into one half of the tone SRAM and
   queues reply `0x03` with status 0. The post-copy call `0x80046C68`
   can also reach a byte sender at `0x8004FED0`. That sender passes
   r0 = `0x42`, r1 = `0x81`, and r2 = 2 to the setup trampoline, then
   sends two units. It is gated by earlier compares inside `0x80046C68`.
   It does not store opcode `0x01`, `0x03`, or `0x22`.
3. Command id 3 stores one byte at `0x40000043` and calls `0x80043EA0`.
   It does not call the send trampoline.

`0x80043EA0` has 44 flash callers. Its body was not reduced to a copy
loop. The eighteen `movs #0x82; lsls #24` bank-2 builders are outside
the callee tree of these arms. **Static** for that walk, depth 5.

### `0x8004A4C0` is the stored-slot side of opcode `0x02`

The opcode `0x02` arm calls it only when the slot word is not
`0xFFFFFFFF`. The edit-buffer path copies `0x1000` bytes in flash and
does not call it. The function's other flash caller is `0x8004CB5A`,
inside `0x8004C900`, which passes the tone base and a halfword from
`0x400077BC`. `0x8004C900` is not the opcode `0x20` arm.

The function saves the payload pointer and the low half of its third
argument. It returns 0 unless three SRAM trampolines
(`0x4000A29D`, `0x4000A26D`, `0x4000A2F9`) and a later call return
nonzero. `0x8004A204` then loads a pointer from the SRAM-built struct
and compares it with `0x80000000`. `blo` consumes that `cmp`. A pointer
below `0x80000000` returns 0. Otherwise the call continues into SRAM
`0x40008FE1`. **Static.** There is no flash copy loop and no `BL` to
the live bank-2 writer on this path. Whether SRAM writes the payload
or reads from that pointer is **unverified**. The host's opcode `0x02`
message carries the `0x1000` bytes and waits for a status reply, and
this arm's reply is opcode `0x03`. **Inferred** that the unequal path
accepts that payload. The editor store above does not call this
function.

## Handler replies under Unicorn

Layer 4 of #509. `scripts/emulate_x3_handlers.py` runs the dispatcher
entry (`bean 2.00` `0x80048C50`, live `0x80048EC8`) in Unicorn 2.1.4,
Thumb, little-endian, in-process. Bean 1.21 is not in this run. The
high copy is mapped at `0x80040000` after each big-endian file word is
reversed. Before the first call the script compares the mapped entry
with `exec_half` and the mapped tone-base pool with `be_word`.
**Static.** The dispatcher fetch in the rows below is **emulated**.

Device RAM is `0x40000000` for `0x100000` bytes and starts at zero.
The request sits at `0x400E0000` as the firmware view: the `0x400a`
header is already removed, and byte 3 of the first word is the table
index. The stack is `0x400F7000`. Writes there are left out of the
device-write list. The firmware stack literal is not used. Each
isolated row zeros device RAM and then stores the gate word. The
editor store is a second machine and keeps RAM across its six calls.

The link register is `0xE1000001` before the call. An SRAM code hook
stops before the SRAM instruction, and the outer loop resumes at the
link register. Stop `returned` means the epilogue reached that
sentinel (`final_pc` `0xE1000000`). **Emulated.** No flash function
was stubbed. No qemu-user process was started. No 8051 code was run.

| Stub | What the harness does | Label |
| --- | --- | --- |
| Gate word, bean `0x40007544`, live `0x40007700` | Stores 1 before every call. A zero word takes the epilogue. | The real SRAM word is absent. **Emulated** that the forced word 1 enters the table. |
| Message, bean `0x40008B35`, live `0x40008D35` | Sets r0 to the request pointer. | Body absent. |
| Send, bean `0x4000A181`, live `0x4000A3FD` | Records r0, r1, r2 and the bytes at r0. Registers stay as they were. | Body absent. r5 staying `0x40` is this stub, so the read's second r1 of `0x400` is the stub. |
| Setup, bean `0x4000A0BD`, live `0x4000A339` | Records r0, r1, r2. Registers stay as they were. | Body absent. r0 is 3 and r1 is `0x0A` on every captured setup. Those immediates are not decoded here. |
| Any other SRAM entry | Sets r0 to 0. The other registers stay as they were. | Body absent. |
| Address 0, one zero page | A load through a 0 return is defined. Those reads are `null_reads` and are not device writes. | The pointer body is still absent. |

r1 on a send, and r2 on a setup, are counted as dwords. **Inferred.**
The host completion counts line up with the captured counts: opcode
`0x01` has a second send of `0x400` dwords (`0x1000` bytes), opcode
`0x03` has one status dword, and opcode `0x22` has a header plus three
dwords. Every captured send and every device write is stored as its
length and SHA-256.

Seventeen rows ran on each image. All 17 stopped `returned`. Bean and
live used the same instruction count, the same `null_reads`, and the
same reply bytes on every row. Addresses differ. The fixture compares
reply views. **Emulated.** The request layouts are the host buffers in
[x3-wire-transactions.md](../reference/x3-wire-transactions.md). Exact
host bytes there are **static** where GearBox builds them. That catalog
is the verified baseline integrated at `ce095438`. The queued reply
bytes are emulation output. They are not a device trace.

| Request | Queued sends, both images | Named memory | Notes |
| --- | --- | --- | --- |
| `0x00` slot `0xFFFFFFFF` | one 4-byte status send, then 1024 dwords. Fresh SRAM SHA-256 `ad7facb2586fc6e966c004d7d1d16b024f5805ff7cb47c7a85dabd8b48892ca7` (4096 zero bytes). Setup r2 = `0x401` | no device write | 72 instructions. Outer read span is the 8-byte firmware view |
| `0x00` slot 1 | none | none | SRAM bean `0x4000A39D` / live `0x4000A619` returned 0. The arm continues only when that call returns 1. 57 instructions |
| `0x02` slot `0xFFFFFFFF` | one 4-byte status send, then one 4-byte zero status dword. Setup r2 = 2 | 4096 bytes at the tone base and one flag byte at bean `0x40006AE7` / live `0x40006C2F`. Digests are in the pin | 4282 instructions. Read span is the whole firmware view |
| `0x02` slot 1 | one 4-byte status send, then one 4-byte all-ones status dword. Setup r2 = 2 | no tone copy | SRAM bean `0x4000A29D` / live `0x4000A519` returned 0. 148 instructions. The payload was not read |
| `0x04` index 0 | one 4-byte status send, then one 4-byte zero status dword. Setup r2 = 2 | 2048 bytes at the tone base, plus one flag byte. Digests are in the pin | 2233 instructions |
| `0x04` index 1 | one 4-byte status send, then one 4-byte zero status dword. Setup r2 = 2 | 2048 bytes at tone base + `0x800`, plus one flag byte. Digests are in the pin | 2235 instructions |
| `0x04` index 2 | one 4-byte status send, then one 4-byte all-ones status dword. Setup r2 = 2 | no tone copy | 126 instructions. The payload was not read |
| `0x12`, `0x13` | none | one byte at `0x40000043`. Digest is in the pin | 195 instructions, 12 null-page reads. The first argument was 0 |
| `0x14` | none | one byte at bean `0x40000D13` / live `0x40000D9F`. Digest is in the pin | 204 instructions, 12 null-page reads |
| `0x15` | none | that same flag byte, plus one byte at `0x40000043` | 296 instructions, 12 null-page reads |
| `0x16` | none | short stores only. Digests are in the pin | 108 instructions, `null_reads` 0. The side sender in the static walk was not observed as a send |
| `0x20` command id 3, value 1 | none | one byte at `0x40000043` on both images. Digest is in the pin | 135 instructions |
| `0x21` id 3, isolated | four 4-byte sends: status, a zero dword, the id dword, and a zero dword. Setup r2 = 4 | no device write | 95 instructions. The value dword follows the byte at `0x40000043` |
| `0x27` slot 1 | none | a 4-byte slot store at bean `0x40006AF4` / live `0x40006C3C`, a 4-byte store at bean `0x40006B00` / live `0x40006C48`, and one byte at bean `0x400077D9` / live `0x40007999`. Digests are in the pin | 80 instructions |
| index `0x10`, layout inferred | none | 16 payload bytes at the tone base, plus one flag byte. Digests are in the pin | 188 instructions. There is no #509 row for this index |
| index `0x11`, layout inferred | none | one byte at `0x40000043`, plus one flag byte. Digests are in the pin | 291 instructions, 12 null-page reads. The send list is empty, so builder `0x800490F8` did not reach its send trampoline |

The short stores around bean `0x40000D13` and live `0x40000D9F` are in
the JSON with address, length, and SHA-256. This page does not name that
block. Full digests are in the JSON.

The failure status on stored-slot `0x02` and on rejected index 2 is the
stub's return 0. **Emulated** for that return. A helper return of 1
was not supplied, so the stored-slot success path stays **unverified**.
Opcodes `0x12` through `0x15` and index `0x11` return after reading the
zero page. **Emulated** that they queue no `0x01`, `0x03`, or `0x22`
send under these stubs. **PARTIAL.** The bodies that would fill the
pointer are absent. Opcode `0x16` also queues none of those three.
Stateful dual-tone, bank-copy, and stored-slot behavior stay open.
SRAM `0x40008FE1`, the far side of `0x8004A4C0`, is not in the stub
list of the editor store. The editor store does not call `0x8004A4C0`.

### Editor store, emulated

One machine per image, RAM kept across the calls. The two tone halves
are synthetic ramps. Byte `0x55` of the first half is forced to 0 and
byte `0x55` of the second half is forced to 1, which is the #509 rule
for command id 3 value 1. **Emulated** that the dispatcher copied those
bytes under the stubs. **Inferred** that the host compares those two
offsets; this run does not show the firmware interpreting offset `0x55`.

1. `0x27` slot 1. The slot store, the following dword, and one byte land
   as in the table. The send list is empty.
2. `0x04` index 0. A 4-byte status send, then a zero status dword. 2048
   bytes land at the tone base.
3. `0x04` index 1. The same reply shape. 2048 bytes land at tone base +
   `0x800`.
4. `0x20` command id 3, value 1. One byte at `0x40000043`. The send
   list is empty.
5. `0x00` slot `0xFFFFFFFF`. A 4-byte status send, then 1024 dwords whose
   SHA-256 is `ad36c841b690dd57a9f0a144690fd8aa7f374a760b05690c9a2af23a634c5a1c`.
   That digest equals the 4096 patched payload bytes, on both images.
6. `0x21` id 3. Four 4-byte sends: status, a zero dword, the id dword,
   and a nonzero value dword. Setup r2 = 4.

The isolated query, on a freshly zeroed machine, ends in the zero dword.
The query after command 3 ends in the other 4-byte digest pinned by the
checker. **Emulated.** Initial SRAM is zeros, so a zero value is the
zeroed image. Query ids above 8 and command ids 1 and 2 were not run.

### Synthetic tone isolation and host control flow

The bean and Live 2.01 dispatcher harness starts each tone half with a
distinct synthetic sentinel. It sends index 0, checks that index 1 remains
unchanged, sends index 1, checks index 0 remains unchanged, then replaces
index 0 and checks index 1 again. Both images pass. **Emulated:** forced
gate, stubbed SRAM helpers, synthetic inputs and retained emulated RAM;
this does not establish hardware behavior or stored-slot persistence.

A separate **synthetic host model**, based on the static flag-clear store
order in the [host catalog](../reference/x3-wire-transactions.md#store),
checks equal and unequal bytes on success and on negative first- or
second-tone results. **Static, Windows PE and macOS i386 Mach-O:** a
negative first result skips the second send, but the comparison still runs;
differing bytes send command 3 even after either failure. The instruction
locations are in the [host catalog](../reference/x3-wire-transactions.md#store).
The reconstructed synthetic model treats statuses as call results;
it does not execute GearBox or establish actual reply and timing behavior.
The command's meaning remains unverified. In separate **emulated** bean
and Live runs, the fixture primes command 3 to 1 and confirms it with a
query, writes two synthetic tones, and then applies the host model's
comparison decision. Equal bytes send no command and the query stays 1;
reversed bytes send command 3 value 0 and the query returns 0. These query
operations are direct fixture probes, not GearBox store messages. The earlier
read and query after editor store are also fixture probes.

### Fixture for the Rust X3 encoder

`research/x3-handler-replies.json` key `encoder_fixture` is the list a
future encoder test can load. Issue #479 has no Rust X3 encoder in
this tree
([pod-x3-parameter-table.md](../reference/pod-x3-parameter-table.md)).
This change does not add one. The fixture is the wire reply, separate
from the `.l6t` IFF layout on that page.

Each row has `name`, `opcode`, `layout_source` (`#509` or
`inferred-layout`), `request`, `bean_stop`, `live_stop`, `bean_reply`,
`live_reply`, and `replies_agree`. `request` holds the host header
word, the command word, the argument words, `payload_length`,
`payload_sha256`, `payload_formula`, `length`, and `host_sha256`.
`host_sha256` is the SHA-256 of the little-endian header dword followed
by the firmware view. A test can rebuild that buffer from the fields
and the formula and compare the digest. The file has no firmware image
and no vendor tone. A request stores `payload_sha256` and
`payload_formula`. Tone copies and short device writes are SHA-256 in
the device-write list. The 16-byte index `0x10` write is that synthetic
ramp, stored as its digest.

`bean_reply` and `live_reply` hold `setup` (the captured r0, r1, r2
triples), `dword_sends` (every one-dword send, as length and SHA-256,
in order), `payload` (`dword_count`, `length`, `sha256`, or null), and
`null_reads`.
`replies_agree` is true when those views match and the stop reasons
match. All 17 rows are true. A Rust test compares the emulated reply
view. SRAM addresses stay in the per-image runs and are not part of
the reply contract. Issue #479 is the capability admission for an
encoder. This fixture does not admit that capability.

## POD X3 Pro 2.10

`scripts/map_x3_pro.py` pins `vendor/installers/tngRack_2.10.x3f` in
[x3-pro.json](../../research/x3-pro.json). The 1.21 pin and the handler
reply pin stay separate files. **Static.** The archive is 682,550 bytes,
MD5 `186b2996fa62051bbb09705374bc421b`, SHA-256
`87ba3da5e38338e2804aed360b14f1385af7bb779e7da995fa17624a43507f1e`.
HEAD product is `0x000C0002` and the version word is `0x02100000`.
ASCII digits at image `0x40` are `0210`. The uncompressed image is
3,366,900 bytes, SHA-256
`aed72903fdbc1b64e172aff09abe45de1b833cf47439de3bfd0b22f964883a53`,
HEAD MD5 `2747ae20e3fd76b23e34e22b3db98654`. The word at file `0x1C`
is not the HEAD version word. Its SHA-256 is in the pin. `blocks()`
requires the version word there, so the bean block chain does not
start at file `0x18`. The L6IA word at file `0x48` equals the sum of
the big-endian words from file `0x4C` for the count at file `0x44`.
The checker recomputed that sum. Unicorn was not run on it. **Static.**

Vector runs sit at file `0x4C` and `0x34A14`. The reset locations are
`0x80040064` and `0x80004064`. The second copy is the first span of
`0x349C8` bytes with link addresses shifted by `0x3C000`. Of the
53,874 words in that span, 50,548 are equal and 3,299 differ by that
delta. Seventeen earlier words and ten words from file `0x349E0`
differ by another amount. The pin records those high-copy file offsets
and one SHA-256 over the pairs. It does not record the words. The low
copy of the pair at high file `0x349F4` is file `0x693BC`. That field
equals the checksum already pinned for the bean and live 256-tone
banks. A header-shaped record at file `0x693A8` matches bean bank
`0x2`, has a version field other than the HEAD version, passes the
published structural checks, and carries that pinned checksum. The
payload SHA-256 matches. This pass did not walk a Pro header chain
and did not recompute that stored word. **Static.**

Model-name records: 218. The set matches bean 2.00 and live 2.01.
`names_only_in_pro` is empty. No extra model-record name.

Preset payloads whose SHA-256 matches the same bean 2.00 bank and the
same live 2.01 bank:

| Bean ids | Pro file offsets | Tones | Payload SHA-256 |
| --- | --- | --- | --- |
| `0x2`, `0xe` | `0x693CC`, `0x29D02C` | 256 | `11e9b1a53dd6c050e2df68ca0db61b654c70280d344024c7313a7f4dfa0e1d9f` |
| `0x3` | `0xE93F0` | 60 | `459ce96c468579cd37bfef35d8d97b8e0003957bba929c2ba9f27a3b5018c817` |
| `0x4` | `0x107414` | 60 | `ff657757399f5bb60964d706f24897fa9c61bcff6251002b889cdca424940adc` |
| `0x5` | `0x125438` | 40 | `48b9711c23b53fc5595e5007a35ecb9d077178a32f9615a03b0957d19f87b773` |
| `0x6` | `0x13945C` | 80 | `2587d6e55d259beb831ade616074acba0000f06e91bd692a120fad8a19262fbf` |
| `0x7` | `0x161480` | 60 | `86074a48adec7e4da715622e44fe4796b59dcc64cf2798534459f4d92e2d9204` |
| `0x8` | `0x17F4A4` | 60 | `dd5f640ff95da827904cb57fd7c0227d6fcf0beb39fb1491fbf1e1dd2cf67c75` |
| `0x9` | `0x19D4C8` | 30 | `f48f499968d8a475a90d14f942e79a64533b16404a4b18a68da05a6f1d7adb83` |
| `0xa` | `0x1AC4EC` | 80 | `60f3eb060cdc7fd2c52cb6243d8eb7d8c284f0553b4f2debd7f83c1728baf525` |
| `0xb` | `0x1D4510` | 30 | `8869d657ec5f99ac3e62bb02b0c52cf97a8ac7a76e6f18099e3d724793b14c70` |

The second 256-tone hit is the same payload as the first. Folder
strings are not linked to these ids.

### Pro reset and RAM initialization

**Static, pinned Pro archive.** The high vector's reset literal points to
`0x80040064`. Its ARM reset path loads a flash source at `0x8006c434` and
copies words to RAM from `0x40000040` up to, but excluding, `0x400085b0`.
It then zeroes `0x400085b0` through `0x4000f980` (exclusive), loads
`0x40004ad5` and branches through it. The low bit selects Thumb state;
the target lies within the copied RAM range. The matching source address
for the target without the Thumb bit is `0x80070ec8` (image file offset
`0x30f14`), assuming the observed contiguous copy. The image and archive
hashes are pinned above. This is static initialization evidence, not an
executed boot or a device observation.

The Thumb decode at that computed entry is not yet reconciled with the
endianness and copy mapping: the first pair did not decode as an expected
entry instruction in the attempted offline view. Do not infer a function
body, message dispatcher, reply path or absent code from it. Resolve the
BE32 halfword order, runtime copy mapping and entry boundary against the
original image before following initialization; the existing bean handler
fixture cannot be pointed at this candidate. If the source mapping proves
incomplete, identify the missing loader or copied image. The Pro-specific
request contract, gate, SRAM helpers and actual receiver effects remain
unverified.

Dispatcher and replies. Eight bean signature groups are counted from
the ignored matcher file: the opcode table, three reply heads, the gate
head, the send pool, a stride add, and the slot compare. Each count is
zero. The pin stores one SHA-256 of those signature lists and does not
store the lists. Three aligned immediates, the PLL base and the bean
and live tone bases, also occur zero times. **Static.** This Pro section
is an index. Unicorn was not started. There is no Pro entry address to
pass to the layer 4 fixture. `emulate_x3_handlers.py --pro` repeats the
count, prints `SKIP`, and leaves the reply JSON on the bean and live
rows. It does not call the bean entry inside this image.

UI labels are complete printable runs in the word-swapped image. The
matcher inputs stay in the ignored file
`analysis/x3-509/pro-matchers.json`. The pin records a semantic id, the
SHA-256 of the matched run, and the counts on Pro, bean 2.00, and live
2.01 (the display version is inferred from the pinned archive fields). A count of 2 is one run in each ARM copy. Pro-only ids with counts
2, 0, 0 are `fx_loop_colon`, the digital-output family (`aes_ebu`,
`aes_ebu_left`, `aes_ebu_right`, `digital_input`, `digital_output_441`,
`digital_output_48`, `digital_output_882`, `digital_output_96`,
`digital_output_aes_in`, `digital_output_spdif_in`, `spdif_left`,
`spdif_right`), the channel labels (`guitar_left`, `guitar_right`,
`line_left`, `line_right`, `line_1`, `line_2`, `mic_left`, `mic_right`,
`gtr_1`, `mic_1`), `stereo_input_marked`, `dual_tone_blends`,
`dual_tone_pairs`, the side and state labels (`side_left`, `side_right`,
`locked`, `stereo`, `muted`, `unmuted`), the effect colon labels other
than `amp_colon`, the rate labels (`rate_441`, `rate_48`, `rate_882`,
`rate_96`, `match`), and the folder ids (`flat`, `high_gain_electric`,
`low_gain_electric`, `fx_heavy_electric`, `songs_for_electric_guitar`,
`elec_d`, `elec_s`, `acous`, `acoustic`, `xtra`). `amp_colon` is 4, 0, 0.
`spdif` is 5, 1, 1. Shared ids `fx_loop`, `acoust`, and
`variax_acoustic` are 2, 2, 2. **Inferred** that the colon form, the
digital input and output labels, and the microphone and line labels are
the Pro FX-loop and output UI. **Unverified** that any of them is a new
host message. No extra opcode was recovered.

## Still open

- Receiver gaps for this page. The 17 bean and live rows are emulated
  dispatcher paths: SRAM bodies are stubs, the gate word is forced to
  1, and address 0 is a zero page. Queued reply bytes are emulation
  output. Exact host request bytes are **static** only where the
  GearBox catalog integrated at `ce095438` and the request layout in
  [x3-wire-transactions.md](../reference/x3-wire-transactions.md)
  record them. Inferred MTF fields, endpoint provenance, transcript
  matching, and untraced receiver helpers stay open. Real SRAM helpers
  stay absent. Stateful dual-tone, bank-copy, and stored-slot success
  stay open. Verified handler evidence stays with
  [#502](https://github.com/guirossibrum/VariaxWorkbench/issues/502).
  Audit depth stays with
  [#503](https://github.com/guirossibrum/VariaxWorkbench/issues/503).
  Capability admission for an encoder stays with
  [#479](https://github.com/guirossibrum/VariaxWorkbench/issues/479).
  This page does not admit a device capability.
- The SRAM body of the send trampoline, an identity handler, and a
  bank copy. The reply opcodes and the editor-store order are in the
  request table above. Layer 4 emulated the dispatcher with those SRAM
  bodies stubbed, and the emulated replies are in the Unicorn section.
  The send body, the identity handler, and the bank copy are still
  absent. The receive pointer is still the message trampoline. Opcode
  `0x27` stores the slot word and the byte value `2` and does not copy
  a tone. Opcode `0x22` is both the shared epilogue and the query reply
  built in the query arm. Indexes `0x10` and `0x11` have arms and no
  name in the #509 catalog. Class `0x10007` has no arm in this table.
  Setups, tuner, Variax/VDI, and the live-only SysEx phrases are still
  open. The bytes that arrive first on USB are still the iteration 3
  MTF record.
- Stored-slot success for opcodes `0x00` and `0x02`. The layer 4 stubs
  return 0, and those arms then take the failure path. A helper return
  of 1 was not supplied. Opcodes `0x12` through `0x15` and index `0x11`
  read the zero page twelve times and queue no `0x01`, `0x03`, or
  `0x22` send. Opcode `0x16` returns with an empty send list. SRAM
  `0x40008FE1` is not reached. Query ids above 8 and command ids 1 and
  2 were not run. Bean 1.21 was not run.
- The instruction address of the block word-sum. The sum itself matches
  every block. The adder did not appear on the init, IRQ, or copy path,
  so Unicorn was not run on it. The PLL Unicorn run on record is the
  four PLL-feed halfwords from iteration 4. Iteration 5 executed
  nothing. Iteration 6 executed nothing. Iteration 7 executed nothing.
  Layer 4 of #509 emulated the opcode dispatcher. The word-sum was
  outside that run.
- The SRAM bytes at those handler addresses and at the bank writer's
  table `0x4000052C`. The `0x3C` vector copy, the 15-byte copy to
  `0x40007746`, and the 4-byte copy to `0x40007758` do not supply them.
  The walker at `0x80040088` has no Thumb caller in either high copy.
  Bean 1.21 also has zero aligned copies of those six addresses.
- A register-level tie from external bank 2 to the CY7C68013A. The part
  is named from the service manuals. The FX2 8051 image is not in either
  2.00 archive or in the bean 1.21 archive, and it is not in the local
  `L6PODX3*.sys`, `l6podx3*.dll`, or GearBox `Line6Audio` files searched
  above. The bean timer install is
  also open: the live site is past the bean high copy.
- The bulk endpoint address. The 8051 image that would name it was not
  found. Both drivers select a pipe and store its handle. Neither driver
  puts the endpoint number in an immediate. Bytes 1 and 3 of an MTF
  record have no store in the builders.
- The Windows x64 descriptor-to-pipe binding and endpoint address; see
  the [host trace](../reference/x3-wire-transactions.md#endpoint).
- Folder names for bank ids `0x03`–`0x0b`. The pair counts match the
  Advanced Guide. The names are not linked.
- Header words at `+0x08`, `+0x18`, and `+0x1c`.
- A Pro opcode for the FX loop or the digital outputs. The archive is
  local and indexed above: product `0x000C0002`, version `0x02100000`.
  The 40-entry table and the bean reply sequences occur zero times, so
  the layer 4 fixture was not started. Workbench HD still infers that
  product id for `kDevName_TNGPro`.
- Whether any region inside `L6TD` is executable. The container is not
  8051 code. A DSP program inside it was not identified.
