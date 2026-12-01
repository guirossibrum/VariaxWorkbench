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

The container, the ARM copies, the model-name records, and a pinned set of
UI phrases are rebuilt from the two archives by the scripts below. MIDI and
SysEx handler addresses, the preset record size and checksum, and a
byte-level match from GearBox 3.72 messages to those handlers are not in
this pass.

```sh
python3 scripts/map_x3_container.py --bean /path/to/tngbean.x3f \
  --live /path/to/tnglive.x3f --check research/x3-container.json
python3 scripts/map_x3_models.py --bean /path/to/tngbean.x3f \
  --live /path/to/tnglive.x3f --check research/x3-models.json
python3 scripts/map_x3_text.py --bean /path/to/tngbean.x3f \
  --live /path/to/tnglive.x3f --check research/x3-text.json
```

The scripts pin the archive SHA-256 values and refuse a different file.
They print JSON with no `--check`. They do not write image bytes.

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
`0x0000D499` and `0x0000D495`. They differ by 4. **Static.** Both are far
smaller than the ARM copy below, so they do not bound that copy.
**Static** comparison. What they count is **unverified**.

The word at `0x48` (bean `0x5FB7DC9E`, live `0x9BE7D813`) does not equal
any of these functions of `image[0x4C : 0x4C + word_at_0x44]`: the byte
sum modulo `2^32`, zlib CRC-32, the first big-endian word of MD5, or the
sum of the aligned little-endian or big-endian 32-bit words modulo `2^32`.
**Static** negative check, recorded in the container index. Twelve bytes
at `0x2C` are likewise unidentified. Calling either field a checksum is
**unverified**.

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
relocation delta. One is the unidentified word at copy offset `0x8` (file
`0x48` in the high copy). One interior bean word is `0x2C00E003` against
`0x2C01E003`. The rest sit in the last bytes of the copy, where the high
copy ends at the low copy's header and the low copy ends at the tail.
**Static** locations. Their meaning is **unverified**.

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

This pass did not recover a handler address for identity, a current-tone
read, an edit-buffer send, a store, a setup, the tuner, Dual Tone, or
Variax/VDI. Those rows stay open. PODxt 3.01's SHARC opcodes are a
different image and were not applied here.

## Model names and banks

`L6TH` occurs once in each image (bean `0x25EA88`, live `0x2646D8`). The
word-reversed name that follows is `TNG Standard Model Set`. **Static.**
The 16 bytes before the marker are unidentified.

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

No preset checksum or fixed preset length was established. Repeated short
names do appear `0x800` bytes apart just before the model set, including
`Bright And Clean` at bean `0x250A64` and `0x251264`. **Static** for those
two offsets. Calling each span a preset is **unverified**.

The 128 user slots and the 32×4 bank labels are the manual's description,
not a structure checked in the image. **Document text.**

### PODxt 3.01

[research/podxt-301-entry.json](../research/podxt-301-entry.json) describes
a different image: product `0003000a`, version `03010000`, 1,048,576
bytes, and a SHARC program table. The X3 images are one type-0 region,
ARM, and about three times as long. The X3 model block above, with kind
tags and `L6TH`, is the X3 layout this pass can defend. A field-by-field
preset or model-id crosswalk to PODxt 3.01 was not built. Compatibility
of stored tones is **unverified**. The Advanced Guide's USB chapter and
the GearBox manual set describe POD X3 tones as the unit's own Dual Tone
presets; this audit does not add a dump format.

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

No GearBox message byte was matched to an ARM or Thumb handler. The
live-only phrases `SYSEX TONE SEND`, `SYSEX TONE RECEIVE`,
`Receiving SysEx Patch`, and `Bad SysEx Format` are the firmware-side
evidence that the live image has a SysEx tone transfer path. The bean
image has none of those four phrases. The path itself is **unverified**.

## Still open

- Handler addresses for identity, reads, edit-buffer sends, stores,
  setups, tuner, Dual Tone, and Variax/VDI, on each image.
- The preset record, its checksum, and the on-image bank directory.
- A crosswalk from the model ids above to the MIDI CC reference's POD X3
  model numbers, and to PODxt 3.01.
- GearBox `*.x3m` layout and the USB or MIDI bytes that carry a tone.
- The X3 Pro archive. Workbench HD infers product `0x000C0002` for
  `kDevName_TNGPro`. That image was not in the local set.
- Whether any span after the ARM copies is a DSP program.
