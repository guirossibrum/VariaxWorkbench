# POD X3 and POD X3 Live firmware audit

Partial static audit for [#502](https://github.com/guirossibrum/VariaxWorkbench/issues/502).
The owner-fetched archives are `vendor/installers/tngbean.x3f` and
`vendor/installers/tnglive.x3f`. An X3 Pro image is not in that directory.
Firmware install stays out of scope. Nothing here was run on a device.

A claim is **static** when it is a byte, hash, instruction encoding, string
offset, or a sentence in a cited manual. It is **inferred** when it groups
those facts. It is **unverified** when it describes runtime behavior, a
checksum algorithm, a second CPU, or a handler address that this pass did
not recover.

## Coverage of this pass

Iteration 1 rebuilt the container, the ARM copies, the model-name records,
and a pinned set of UI phrases. Iteration 2 adds the image-block word-sum,
the 0x800-byte tone records, the model crosswalk, and the GearBox 3.72
property buffers. It still does not have an ARM address for identity,
edit-buffer read or send, stored-preset read or store, setups, tuner,
Dual Tone, Variax/VDI, or the live-only SysEx phrases. The word-sum was
recomputed over every block. The firmware instructions that add those words
were not isolated, and they were not executed.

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
```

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
POD X3 Pro ([line6-editor-map.md](line6-editor-map.md)). These HEAD product
words are the first two of those ids. Workbench HD's device table maps USB
`0x414B` to id `0xC0001` under the symbol `kDevName_TNGLive`
([workbench-hd-inventory.md](workbench-hd-inventory.md)). The MIDI CC
reference calls the desktop unit the Bean. GearBox 3.72's ASIO driver
strings, cited below, use "POD X3", "POD X3 Live", and "POD X3 Pro" as
three names. No local archive here has product `0x000C0002`.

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
ARM-to-Thumb interwork into `0x800400D5`. The following halfwords, with the
high halfword of each big-endian word taken first, disassemble as Thumb
(`LDR` into `R4`–`R7`, then `BX R4`) in `bean-thumb-entry.s`. **Static**
for that prefix. The linear sweep then enters a literal pool.

The DSP56300 disassembler was not used. The vector encoding is ARM. A
second instruction set in the bytes after the two ARM copies was not
identified. **Unverified** whether any later span is DSP code.

UI text and model names are stored with the four bytes of each 32-bit word
reversed. The markers `L6IA` and `L6TH` are stored in file order.
**Static.**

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
that note. The X3 host buffer is the `0x400a` property block, and its
on-wire USB framing after the vtable call was not recovered. **Unverified**
framing.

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

The adding routine's instruction address was not isolated. `qemu-armeb`
11.1.2 is installed. Unicorn is not installed in this Python, and this
pass did not pip-install it. The firmware bytes were not executed.
**Unverified** which instructions compute the sum.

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
word-reversed order. **Static.** No second instruction set was identified.
Calling block `0x0d` a DSP program is **unverified**. It is the remainder
of the same word-sum container.

### PODxt 3.01

[research/podxt-301-entry.json](../research/podxt-301-entry.json) describes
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
vtable and does not add `F0` in the decompiled body. The USB bytes after
that call were not recovered.

None of those host constants was found as an ARM handler, as the search
in the handler section records. The live-only phrases `SYSEX TONE SEND`,
`SYSEX TONE RECEIVE`, `Receiving SysEx Patch`, and `Bad SysEx Format`
remain the firmware-side evidence of a live SysEx tone path. The path's
request and reply bytes are **unverified**.

## Still open

- ARM addresses, request bytes, reply bytes, and side effects for identity,
  edit-buffer read and send, stored read and store, setups, tuner, Dual
  Tone dispatch, Variax/VDI, and the live-only SysEx phrases.
- The instruction address of the block word-sum, and an emulator run of
  those firmware bytes. The sum itself matches every block.
- USB framing after GearBox's `0x90000` vtable call, and the `*.x3m` file
  layout beyond the two `0x800` tone blobs.
- Folder names for bank ids `0x03`–`0x0b`. The pair counts match the
  Advanced Guide. The names are not linked.
- Header words at `+0x08`, `+0x18`, and `+0x1c`.
- The X3 Pro archive. Workbench HD infers product `0x000C0002` for
  `kDevName_TNGPro`. That image was not in the local set.
- A processor for block `0x0d`, if it is anything other than the data tail
  of this container.
