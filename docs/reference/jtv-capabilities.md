# Tyler Variax capability and control matrix

Issue [#507](https://github.com/guirossibrum/VariaxWorkbench/issues/507),
a layer of [#503](https://github.com/guirossibrum/VariaxWorkbench/issues/503).
The question is which controls, names, banks and tunings firmware 2.23 and
Workbench HD 2.15 select from the one-byte model field, for the James Tyler
Variax, Variax Standard and Shuriken guitars named by that field.

JTV remains catalogue-only in this repository. This page records evidence.
It does not open an implementation queue. Implementation waits on
[#476](https://github.com/guirossibrum/VariaxWorkbench/issues/476) after the
[#503](https://github.com/guirossibrum/VariaxWorkbench/issues/503) layers.
The Variax 300/600 model table is a different product (`0x00070004`) and is
not copied here.

Every claim is labeled:

| Label | Meaning on this page |
| --- | --- |
| **Static.** | An instruction, immediate, string, table word or printed manual sentence that was read offline. |
| **Inferred.** | A reading that joins two static facts. The join can be wrong. |
| **Unverified.** | Not observed. No guitar, no Workbench HD process, and no CRT `pow` were run. |
| **Emulated.** | Not used. This layer did not execute the vendor applications or the DSP56300 emulator. |

The [program index](../../research/jtv-223-programs.json) check passed:
65 program checksums and five type-2 blocks. Tuning and bank names below
are that index. Coefficient hashes were recomputed from the same archive.

## Source pins

| Source | Pin |
| --- | --- |
| Firmware archive | `vendor/installers/TylerVariax_2.23.vxf`, 467,080 bytes, SHA-256 `2fef487fa9e16ff0db123d8c7a53ffc8bfdcdf0cf7e100d20f91f305f10f01cf`. One product key, `0x00070005`. |
| Program index | `research/jtv-223-programs.json`, checked against that archive. |
| macOS Workbench HD 2.15 | Mach-O SHA-256 `531bbcf1a187afe4243c9e48af491acb64841f3986383bb099c69fd9a0be1fe8`. Addresses below are VM addresses. |
| Windows Workbench HD 2.15 | PE32 SHA-256 `be268d1a7e22ce792e9055152a81bb013edd8047fb87c2236dd4bce057f8a3cd`, image base `0x00400000`. Stripped. |
| James Tyler Variax Pilot's Guide | Rev F, part `40-00-0196`, 13 pages, SHA-256 `68ad757dd8dc7d848a68fa9963277b01c3df66578f47495c007c02510fb8fbec`. Page 13 of the tuning tables was rendered and read. |
| Variax Standard Pilot's Guide | Rev C, part `40-00-0364`, SHA-256 `0b2db8d995a54a59962b326028678f50f13e432b06c66ebcafd949e92916e69c`. |
| Shuriken Pilot's Guide | None under `vendor/manuals/`. |

Workbench HD was not launched. The Windows and macOS comparisons are
instruction and byte comparisons. Private notes stay under the main
checkout's ignored `analysis/jtv-507/`.

The live model byte is firmware `Y:0x0757`. Opcode `0x18` selector 0 reads
it. Selector `0x55` writes the next word to `Y:0x0757` and `Y:0x06E8`, then
calls `P:0x27B7` and `P:0x27AA`. **Static.** Workbench HD detection sends
`18 00 00`. **Static** in the host inventory. A host sender for selector
`0x55` was not found in this pass. **Unverified.**

The Mac host copies that byte to `GuitarComm+0x218`. **Static**
(`JTVDetectCallback` `0x100013d92`, as already inventoried). The Windows
device-info function reads the same numeric byte. **Static** at `0x4202e4`.

## Model-byte matrix

Host Device Info and the Mac backup label do not group the bytes the same
way as the firmware directories. Read each column on its own.

| Byte | Mac and Windows Device Info label | Backup label, when the backup flag is set and a guitar id is present | Knob-name table | Bank-name table | Firmware tuning directory | Firmware bank directory | Coefficient address | Image id | Byte-3 selector remap |
| ---: | --- | --- | --- | --- | --- | --- | --- | ---: | --- |
| 0 | append ` (JTV-59)` | `JTV-59` | classic | classic | middle | classic | `0x16FF` | 1, the default | no |
| 1 | append ` (JTV-69)` | `JTV-69` | classic | classic | classic | classic | `0x16FF` | 2 | no |
| 2 | append ` (JTV-89)` | `JTV-89` | JTV-89 | classic | middle | classic | `0x171D` | 3 | no |
| 3 | append ` (JTV-59)` | `JTV-59` | classic | classic | classic | classic | `0x173B` | 1 | yes |
| 4 | append ` (JTV-89F)` | `JTV-89F` | JTV-89 | classic | middle | classic | `0x171D` | 3 | no |
| 5 | replace with `Variax Standard` | `Variax Std` | classic | classic | classic | classic | `0x1759` | 4 | no |
| 6 | replace with `Shuriken Variax SR270` | `Shuriken Variax SR270` | Shuriken | Shuriken | Shuriken | Shuriken | `0x1777` | 5 | no |
| 7 | replace with `Shuriken Variax SR250` | `Shuriken Variax SR250` | Shuriken | Shuriken | Shuriken | Shuriken | `0x1795` | 5 | no |
| other | append ` (JTV-59)` | `JTV-59` | classic | classic | middle | classic | `0x16FF` | 1 | no |

The coefficient address is the immediate the kernel stores in `r3`. The
multiply reads `x:(r3)` at that address. Loader tag 2 and loader tag 1
both occupy the address, and the two images differ at every base. The
field map is below. Host program math is a different object and belongs
to [#504](https://github.com/guirossibrum/VariaxWorkbench/issues/504).

Device Info is **static** on both executables. Mac `SetWidgets`
`0x10003b7ae` appends or replaces under product `0x00070005`. Windows
`0x4202dc` compares the product with `0x00070005`, subtracts one from the
model byte, and dispatches a 7-entry jump table at `0x420538`. Bytes 1, 2
and 4 append ` (JTV-69)`, ` (JTV-89)` and ` (JTV-89F)`. Byte 3 is an
explicit jump to the same append as the out-of-range path, ` (JTV-59)`.
Bytes 5, 6 and 7 call a different string function with `Variax Standard`,
`Shuriken Variax SR270` and `Shuriken Variax SR250`. **Static.**

The image id is the same integer on both hosts when the product is
`0x00070005`. Mac `SetWidgets` `0x10003b7ae` passes the seven
little-endian ints at `0x1000ea2e0`, `2, 3, 1, 3, 4, 5, 5`, indexed by
`byte - 1` for bytes 1 through 7, to `XGWidget::SetVal`. Byte 0 keeps 1.
**Static.** Windows `0x420090` compares the product with `0x00070005` at
`0x4204b1`. Any other product passes 0. For this product it decrements
the model byte and dispatches the jump table at `0x420554`: bytes 1
through 7 pass 2, 3, 1, 3, 4, 5 and 5. Byte 0 and any byte outside 1
through 7 pass 1. That integer is the first argument of `0x487700` on
the widget opened with the fourcc `dimg`. **Static.** The 28-byte Mac
table is absent from the Windows image. The Windows integers are this
switch. The string jump table at `0x420538` is a different table. What
either integer draws is **unverified.**

The backup labels are the same switch on both hosts. Mac
`BackupGuitarPresets` `0x100033936` does not test product `0x00070005`
in the switch that was read. A cleared backup flag forces `User`. A set
flag with guitar id `-1` leaves `JTV`. Otherwise the matrix column
applies. **Static.** Windows `0x437520` does the same. A cleared flag
selects the string `User`. Guitar id `-1` leaves the string `JTV` stored
before the compare. Otherwise the model byte decrements and dispatches
the jump table at `0x437924`: bytes 1 through 7 select `JTV-69`,
`JTV-89`, `JTV-59`, `JTV-89F`, `Variax Std`, `Shuriken Variax SR270`
and `Shuriken Variax SR250`. Byte 0 and any other byte select `JTV-59`.
That switch does not test product `0x00070005`. **Static.** Both
filenames use
`%s Backup %s-%02d-%d %d.%02d.%02d%s.bun`. **Static.**

JTV-59 versus JTV-59P, JTV-69 versus JTV-69S, and the US case variants in
the James Tyler guide are handbook hardware variants. They are not further
model bytes. **Static** in Rev F, "What's in the Box". Which physical
JTV-59 reports byte 0 and which reports byte 3 is **unverified.** No owner
guitar was read.

## Knob names

`GetGuitarAltTuningKnobName` (`0x10000d728`) returns one of three tables
from the live model byte. Index 0 through 10 is accepted. Index 11 and
above returns `0x80000008`. **Static.** The physical knob has a MODEL
detent plus STANDARD plus ten replaceable tunings. The host tables have
eleven names and skip MODEL. **Inferred** from that bound together with
the twelve firmware selectors below. Both Pilot's Guides say the
Alternate Tuning knob has ten pre-loaded tunings, STANDARD cannot be
edited, and MODEL is the position that follows the current guitar model.
**Static.**

Windows has the same three ordered pointer tables. **Static.**

| Table | Mac VM | Windows VA | Used for bytes |
| --- | --- | --- | --- |
| `altTuningKnobNames` | `0x10013a910` | `0x0050e6a4` | 0, 1, 3, 5, and every byte other than 2, 4, 6, 7 |
| `altTuningKnobNamesJtv89` | `0x10013a970` | `0x0050e6d0` | 2, 4 |
| `altTuningKnobNamesShuriken` | `0x10013a9d0` | `0x0050e6fc` | 6, 7 |

Classic, in order: `STANDARD`, `DROP D`, `1/2 DOWN`, `DROP Db`, `1 DOWN`,
`DADGAD`, `OPEN D`, `BLUES G`, `RESO G`, `OPEN A`, `BARITONE`.

JTV-89, in order: `STANDARD`, `DROP D`, `1/2 DOWN`, `DROP Db`, `1 DOWN`,
`DROP C`, `m3 DOWN`, `DROP B`, `M3 DOWN`, `DROP Bb`, `BARITONE`.

Shuriken, in order: `STANDARD`, `USER I`, `USER II`, `USER III`, `USER IV`,
`1 DOWN`, `2 DOWN`, `DROP C`, `BARITONE`, `DROP A`, `OCTAVE`.

The ordered C strings, each with its terminating NUL, have these SHA-256
values on Mac: classic
`42390ef83c89f6bf3b0067638068bb42c592a031d0f4312324aa244b834a37cd`,
JTV-89
`f5d76191cdf9537c865134ed7ac7fcdfa323c6262e004b99bdc0d0a29f9110a9`,
Shuriken
`0b5909d1e760c2a017ebffeb83847be28595a412a6daec9f7f9d3f5d391c6735`.
The Windows pointer runs resolve to the same three lists. The Windows
string pool does not store each list as one contiguous blob. **Static.**

## Firmware tuning directories

`P:0x27B7` loads `Y:0x0757` and selects one directory. Bytes 1, 3 and 5
use offset base `Y:0x19C4` and names at `Y:0x1A9C`. Bytes 6 and 7 use
offset base `Y:0x19C4 + 0x90` and names at `Y:0x1AF0`. Every other byte,
including 0, 2 and 4, uses offset base `Y:0x19C4 + 0x48` and names at
`Y:0x1AC6`. The copy is `0x48` words of offsets into `Y:0x069F` and
`Y:0x07DA`, then twelve names. **Static.** The same three-way split on
bytes 2 or 4, bytes 6 or 7, and the rest is at `P:0x2F18`. **Static.**

Each record is six signed semitone integers on the scale `12 / 2^23`.
The archive words sit within one LSB of those integers. String order in
the table is the order stored in the directory. The program index calls
it treble to bass because Drop D's nonzero word is the last word.
**Inferred** label, **static** integers. Handbook tables are low to high.
**Static.**

### Classic directory, bytes 1, 3 and 5

| Selector | Firmware name | Words, stored order | Low to high, from those words |
| ---: | --- | --- | --- |
| 0 | `MODEL` | `0 0 0 0 0 0` | E A D G B E |
| 1 | `STANDARD` | `0 0 0 0 0 0` | E A D G B E |
| 2 | `DROP D` | `0 0 0 0 0 -2` | D A D G B E |
| 3 | `HALF DOWN` | `-1 -1 -1 -1 -1 -1` | Eb Ab Db Gb Bb Eb |
| 4 | `DROP Db` | `-1 -1 -1 -1 -1 -3` | Db Ab Db Gb Bb Eb |
| 5 | `ONE DOWN` | `-2 -2 -2 -2 -2 -2` | D G C F A D |
| 6 | `DADGAD` | `-2 -2 0 0 0 -2` | D A D G A D |
| 7 | `OPEN D` | `-2 -2 -1 0 0 -2` | D A D F# A D |
| 8 | `BLUES` | `-2 0 0 0 -2 -2` | D G D G B D |
| 9 | `RESO` | `-2 0 0 0 2 3` | G B D G B D |
| 10 | `OPEN A` | `0 -2 -3 -1 0 0` | E A C# E A E |
| 11 | `BARITONE` | `-5 -5 -5 -5 -5 -5` | B E A D F# B |

James Tyler Rev F page 13 and the Variax Standard guide print this set
for JTV-59/59P, JTV-69/69S and Variax Standard, under the host spellings
`1/2 DOWN`, `1 DOWN`, `BLUES G` and `RESO G`. The pitches match the
integers above. **Static.** Firmware spells `HALF DOWN`, `ONE DOWN`,
`BLUES` and `RESO`. **Static.**

### Middle directory, bytes 0, 2, 4 and every other unlisted byte

Selectors 0 through 5 match the classic rows, including `HALF DOWN` and
`DROP Db`. Selectors 6 through 11:

| Selector | Firmware name | Words, stored order | Low to high |
| ---: | --- | --- | --- |
| 6 | `DROP C` | `-2 -2 -2 -2 -2 -4` | C G C F A D |
| 7 | `m3 DOWN` | `-3 -3 -3 -3 -3 -3` | Db Gb B E Ab Db |
| 8 | `DROP B` | `-3 -3 -3 -3 -3 -5` | B Gb B E Ab Db |
| 9 | `M3 DOWN` | `-4 -4 -4 -4 -4 -4` | C F Bb Eb G C |
| 10 | `DROP Bb` | `-4 -4 -4 -4 -4 -6` | Bb F Bb Eb G C |
| 11 | `BARITONE` | `-5 -5 -5 -5 -5 -5` | B E A D F# B |

The JTV-89/89F table on Rev F page 13 matches these pitches, with one
printed exception recorded under mismatches. Host knob names for bytes
2 and 4 match these firmware names, with `1/2 DOWN` and `1 DOWN` where
firmware says `HALF DOWN` and `ONE DOWN`. **Static.**

Byte 0 uses this directory in firmware and the classic knob-name table
in the host. **Static.** That split is a mismatch, below.

### Shuriken directory, bytes 6 and 7

| Selector | Firmware name | Words, stored order | Low to high |
| ---: | --- | --- | --- |
| 0 | `MODEL` | `0 0 0 0 0 0` | E A D G B E |
| 1 | `STANDARD` | `0 0 0 0 0 0` | E A D G B E |
| 2 | `USER I` | `-2 -2 0 0 0 -2` | D A D G A D |
| 3 | `USER II` | `0 0 4 2 2 0` | E B E B B E |
| 4 | `USER III` | `-7 -2 -10 -5 -12 -12` | E A A A A A |
| 5 | `USER IV` | `0 5 -3 2 -5 -5` | B E E E E E |
| 6 | `ONE DOWN` | `-2 -2 -2 -2 -2 -2` | D G C F A D |
| 7 | `TWO DOWN` | `-4 -4 -4 -4 -4 -4` | C F Bb Eb G C |
| 8 | `DROP C` | `-2 -2 -2 -2 -2 -4` | C G C F A D |
| 9 | `BARITONE` | `-5 -5 -5 -5 -5 -5` | B E A D F# B |
| 10 | `DROP A` | `-5 -4 -5 -5 -5 -7` | A E A D G B |
| 11 | `OCTAVE` | `-12 -12 -12 -12 -12 -12` | E A D G B E, one octave down |

Host names match, with `2 DOWN` where firmware says `TWO DOWN`.
**Static.** No local Pilot's Guide confirms the pitches or the physical
knob labels. **Unverified** against a manual.

## Host tuning seed, and the integer comparison

`WB2GuitarData`'s constructor (`0x10000824a`) always copies offsets from
`defaultAltTunings` at Mac `0x1000e80d0`. The model byte changes the name
this constructor stores. It does not select a second offset table.
**Static.** `GetGuitarAltTuningKnobName` later ignores the stored name
and reads the live model byte. **Static.** The constructor clears the
modified flag and fills both tuning copies from this seed. A later
successful opcode `0x1B` replaces both copies. The seed is what those
copies hold until that reply. The send path is below.

The 66 seed bytes are SHA-256
`80e86cd0f41a9362be0850ee764bbf469a526754d8afc41f147ed6bb0b7b10e6`.
The Windows EXE contains those exact bytes at file offset `0x10d328`.
**Static.** Each byte is converted with a signed integer to binary32
cast and stored with `SetTune` slot 0 through 5. **Static.** There is
no `pow` on this path.

| Host row | Name stored for the classic table | Slots 0..5 | Classic firmware words | Reversed slots equal the firmware words |
| ---: | --- | --- | --- | --- |
| 0 | `STANDARD` | `0 0 0 0 0 0` | `0 0 0 0 0 0` | yes |
| 1 | `DROP D` | `-2 0 0 0 0 0` | `0 0 0 0 0 -2` | yes |
| 2 | `1/2 DOWN` | `-1 -1 -1 -1 -1 -1` | `-1 -1 -1 -1 -1 -1` | yes |
| 3 | `DROP Db` | `-3 -1 -1 -1 -1 -1` | `-1 -1 -1 -1 -1 -3` | yes |
| 4 | `1 DOWN` | `-2 -2 -2 -2 -2 -2` | `-2 -2 -2 -2 -2 -2` | yes |
| 5 | `DADGAD` | `-2 0 0 0 -2 -2` | `-2 -2 0 0 0 -2` | yes |
| 6 | `OPEN D` | `-2 0 0 -1 -2 -2` | `-2 -2 -1 0 0 -2` | yes |
| 7 | `BLUES G` | `3 1 -2 -5 -6 3` | `-2 0 0 0 -2 -2` | no |
| 8 | `RESO G` | `-2 -2 0 0 0 -2` | `-2 0 0 0 2 3` | no |
| 9 | `OPEN A` | `0 0 2 2 2 0` | `0 -2 -3 -1 0 0` | no |
| 10 | `BARITONE` | `-5 -5 -5 -5 -5 -5` | `-5 -5 -5 -5 -5 -5` | yes |

Eight rows match the firmware integers once host slot 0 is aligned with
the firmware's last word. **Static** integers. Drop D is the anchor for
that alignment: the `-2` is host slot 0 and firmware word 5. **Static.**

The Strings panel calls String 6 the low E and gives that widget id
`2197815302`, whose low 16 bits are 6. String 1's widget low 16 bits
are 1. `SetTune` slot `i` is parameter index `i + 1` in the earlier
tuning-record trace. That trace puts slot 0 on the high E. The Drop D
alignment puts slot 0 on the bass string. Those two readings disagree.
Which physical string is slot 0 was not observed on a guitar.
**Unverified.** The integer reversal itself does not depend on that
observation.

`BLUES G`, `RESO G` and `OPEN A` do not match the firmware integers in
either order. **Static.** The `RESO G` seed `-2 -2 0 0 0 -2` is the
firmware `DADGAD` vector. Read low to high with slot 0 as the bass
string, it is also the handbook Blues G pattern D G D G B D, while the
paired name is `RESO G`. **Static** integers. The guitar's factory
tuning is the firmware directory, which matches the Pilot's Guides for
Blues G, Reso G and Open A. The host seed is a different triple.
**Static.**

JTV-89 and Shuriken knob *names* change with the model byte. Their
constructor *offsets* stay this one classic seed until a device read.
**Static.**

## What a tuning commit sends

Opcode `0x3D` is the alternate-tuning write. Opcode `0x43` is a different
write: it stores the six preset alternate-tuning words at `Y:0x1533`.
The three seed mismatches are on the `0x3D` path.

Mac `WB2GuitarComm::SendAltTuning` (`0x1000152f6`) calls
`WB2AltTuning::ToSysEx` (`0x100008090`). `GetTune` (`0x100007c92`) reads
parameter `slot + 1` for slots 0 through 5, so the six words leave in
constructor slot order. `PitchToFractionalVXWORD` (`0x10003024e`) divides
the semitone value by 12, clamps it to −1 through +1, multiplies by
8,388,607.0, adds `+0.5` or `−0.5` from `0x1000e9e80`, truncates toward
zero with `cvttsd2si`, and masks with `0xFFFFFF`. **Static.** The frame
is `0x51` bytes. The opcode byte is `0x3D`. The selector byte is
`(index + 1) & 0x7F`.

Windows `0x40c5c0` builds that same frame. `0x405820` reads parameters
1 through 6, divides by 12, clamps to −1 through +1, and stores with
`fistpll` after OR-ing `0x0C00` into the x87 control word. That
control-word field selects truncation toward zero. The result is masked
with `0xFFFFFF`. **Static.** The non-negative arm adds the double
`+0.5` at `0x4F11E8`. **Static.** The negative arm's `−0.5` is the
decompiled branch, the same pair the Mac encoder uses. Windows
`0x40e1c0` sign-extends each seed byte at `0x50e728` and stores it with `fild` /
`fstp`. The model byte selects the name table in that constructor. The
offset bytes stay the one seed. **Static.**

Firmware `0x3D` at `P:0x33BD` reads the selector, executes
`mpyi +#3, x1, A`, and saves A0. On this DSP56300 encoding, `mpyi`
places `(source * immediate) << 1` in A0, so A0 is `selector * 6`. The
six pitch words are stored unchanged at
`Y:0x07DA + selector * 6 + string` and at
`Y:0x069F + selector * 6 + string`. The six name words are stored at
`Y:0x0699 + 0x50 + selector * 6 + string`. The handler then calls
`P:0x313E` and `P:0x27AA`. **Static.** Opcode `0x1B` at `P:0x32C3` reads
those words back with the same `mpyi` stride. **Static.**

`P:0x27B7` copies `0x48` directory words, in selector order, into both
live windows starting at `Y:0x069F` and `Y:0x07DA`. **Static.** The host
selector is `index + 1`, so host row `i` writes firmware selector
`i + 1`. Selector 0 stays the directory's `MODEL` record. Host row 7
(`BLUES G`) writes selector 8 (`BLUES`). Host row 8 (`RESO G`) writes
selector 9 (`RESO`). Host row 9 (`OPEN A`) writes selector 10
(`OPEN A`). Host row 3 (`DROP Db`) writes selector 4 (`DROP Db`).

Mac `CommitGuitarAltTunings` (`0x10000d9ee`) encodes the object at
`this + 0x18` when the flag at `this + 0xE88` is 0, and the object at
`this + 0x750` when the flag is 1. Windows `0x4138a0` encodes
`index * 0x98 + 0x0C` when the flag at `+0xD1C` is 0, and
`index * 0x98 + 0x694` when the flag is 1. **Static.** The constructor
clears the flag after filling both copies, so the first unmodified
commit encodes the seed. A successful transfer-type 4 completion
(`0x1B`) copies the reply onto both objects and clears the flag: Mac
`GtrNotify_XferCompleted` (`0x100009638`) case 4, and Windows `0x40e730`
case 4, whose first copy source is the completion argument at offset
`0x48`. **Static.** A failed `0x3D` copies the stored object back over
the edited object and clears the flag. **Static.**

Mac `SyncGuitarAltTunings` (`0x10000e104`) only requests. The dialog
init calls it and does not call `SendAltTuning`. The dialog actions
that pass true do send one slot: `OnWidgetNotify` (`0x10003aa30`) case
`0x66` rename, case `0x68` copy, and case `0x6a` swap, plus
`DoGtrAltTuningRename` (`0x10003ac60`). **Static.** The only Windows
caller of the `0x3D` sender found in this pass is the commit at
`0x4138a0`. **Static** for that call search.

The six semitone numbers that enter the encoder are therefore:

- the constructor seed, when a commit runs while the flag is clear and
  no successful `0x1B` has replaced the stored object
- the guitar reply, after a successful `0x1B`, because both copies then
  hold that reply and the flag is clear
- the edited object, when the flag is set

For `BLUES G`, `RESO G` and `OPEN A`, a seed commit encodes
`3 1 -2 -5 -6 3`, `-2 -2 0 0 0 -2` and `0 0 2 2 2 0`. Firmware stores
those 24-bit words as the encoder emitted them. The directory install
leaves `-2 0 0 0 -2 -2`, `-2 0 0 0 2 3` and `0 -2 -3 -1 0 0` in those
three selectors until such a commit. Connecting, and opening the tuning
dialog, request the guitar's words. They do not send the seed.
**Static** for the two integer vectors and for which object the commit
selects. The sounded string order of slot 0 remains **unverified.**

`DROP Db` is the same pair of vectors either way. The seed
`-3 -1 -1 -1 -1 -1` is the firmware integer `-1 -1 -1 -1 -1 -3`
reversed, and a seed commit of host row 3 writes selector 4. Rev F page
13 prints `Db Ab Db Gb Bb Eb` for JTV-59/69 and `Db Ab Eb Gb Bb Eb` for
JTV-89/89F. Both firmware directories store `-1 -1 -1 -1 -1 -3` for
`DROP Db`, which the low-to-high reading renders as
`Db Ab Db Gb Bb Eb`. The host seed is the same six integers reversed.
Neither vector is the printed JTV-89 third note `Eb`. That printed note
is a guide discrepancy. It is not a wire value.

## Bank names

Host bank tables have exactly twelve names. Mac
`WB2PresetBundle::SetTargetDevice` (`0x100023168`) and `FromStream`
(`0x1000234c8`) use `ShurikenBankNames` when `(model_byte & 0xfe) == 6`,
and `defaultBankNames` otherwise. `FromStream` replaces names stored in
the file with that table. **Static.** Windows pointer runs at
`0x0050bb88` and `0x0050bbb8` resolve to the same two ordered lists.
**Static.**

Classic host names: `Custom 1`, `T-Model`, `Spank`, `Lester`, `Special`,
`R-Billy`, `Chime`, `Semi`, `Jazzbox`, `Acoustic`, `Reso`, `Custom 2`.
SHA-256 of the twelve NUL-terminated Mac strings:
`8361e6ce9bb269e2c8e221918435a1588baef3674caf9abb0709b098f3968507`.

Shuriken host names: `User I`, `User II`, `User III`, `User IV`,
`Shuriken`, `T-Model`, `Spank`, `Lester`, `Acoustic`, `Jazz`, `World`,
`Twang`. SHA-256
`f79acdf01b0e6046a41ec4f79588e1d0a5c15da27765a2953a074e350b75f164`.

Firmware copies 132 words, 22 names of 6 words, at `P:0x3AB0` and again
on the settings path at `P:0x2529`. Bytes 6 and 7 select `Y:0x1BC1`.
Every other byte selects `Y:0x1B1A`. **Static.**

Classic firmware names, in order: `CUSTOM 1`, `F-T-MODEL`, `F-SPANK`,
`F-LESTER`, `F-SPECIAL`, `F-R-BILLY`, `F-CHIME`, `F-SEMI`, `F-JAZZBOX`,
`F-ACOUSTIC`, `F-RESO`, `CUSTOM 2`, then `U-` copies of the ten
instrument banks. The first twelve, with the `F-` prefix removed, are
the host classic names in the same order, apart from capitalization.
**Static** strings. The correspondence of host bank 0 with firmware
entry 0 is **inferred** from that order. The host table has no `U-`
names.

Shuriken firmware names, in order: `USER I`, `USER II`, `USER III`,
`USER IV`, `F-SHURIKEN`, `F-T-MODEL`, `F-SPANK`, `F-LESTER`,
`F-ACOUSTIC`, `F-JAZZ`, `F-WORLD`, `F-TWANG`, `CUSTOM 1`, `CUSTOM 2`,
then `U-` copies of Shuriken through Twang. The first twelve, with `F-`
removed, match the host Shuriken names in order, apart from
capitalization. **Static.** The host list has no `CUSTOM 1` or
`CUSTOM 2`. The James Tyler and Standard guides put Custom 1 at the
start of the knob and Custom 2 at the end. **Static** in those guides.
Whether a Shuriken knob is labeled with the host's twelve names is
**unverified.** No Shuriken manual is in the local set.

Both guides say each bank holds five models and the guitar has 60
Guitar Model preset locations. Firmware `0x61` accepts slots 0 through
59 for every model byte. **Static** in the dispatch notes and the
guides. A separate selection window at `P:0x2D09` accepts indexes 5
through 54 unless the byte is 6 or 7, in which case the window is 20
through 59, or the byte is 3, in which case a position remap runs
before the same 5-through-54 test. **Static** control flow. That window
does not change the `0x61` store limit. What the window selects is
**unverified.**

## Handbook positions

Both guides number position 1 at the bridge and position 5 at the neck.
JTV-69/69S, JTV-89/89F and Variax Standard describe a five-position
selector. JTV-59/59P describes a three-position selector and tells the
reader to push the Alternate Tuning knob to reach positions 2 and 4.
**Static.** Firmware paths that test the model byte for a three-way
remap are listed below. Joining those paths to the JTV-59 switch is
**inferred.**

Electric volume and tone follow the modeled instrument. The JTV Spank
note says the tone control also works on the bridge pickup. Acoustic
volume is level, and acoustic tone is a modeled microphone position.
On Reso position 2 the tone control is the drone level. **Static** in
both guides.

| Bank | Positions 1, 3, 5 | Positions 2 and 4 | 12-string positions |
| --- | --- | --- | --- |
| T-Model | 1960 Fender Telecaster Custom: bridge, bridge+neck, neck | Widerange humbucker bridge; Widerange humbucker neck | none |
| Spank | 1959 Fender Stratocaster: bridge, middle, neck | bridge+middle; neck+middle | none |
| Lester | 1959 Gibson Les Paul Standard: bridge, bridge+neck, neck | P90 bridge; P90 neck | none |
| Special | 1955 Gibson Les Paul Special: bridge, bridge+neck, neck | 1976 Gibson Firebird V bridge; Firebird V neck | none |
| R-Billy | 1959 Gretsch 6120: bridge, bridge+neck, neck | 1959 Gretsch Duo Jet bridge; Duo Jet neck | none |
| Chime | 1966 Rickenbacker 370: bridge, bridge+neck, neck | 12-string bridge; 12-string neck | 2 and 4 |
| Semi | 1961 Gibson ES-335: bridge, bridge+neck, neck | 1964 Epiphone Casino bridge; Casino neck | none |
| Jazzbox | 1954 Gibson ES-175: bridge, bridge+neck, neck | 1953 Gibson Super 400 bridge; Super 400 neck | none |
| Acoustic | 1959 Martin D-28; 1967 Martin O-18; 1995 Gibson J-200 | 1970 Martin D12-28; 1966 Guild F212 | 2 and 4 |
| Reso | 1935 Dobro Model 32; 1999 Jerry Jones Shorthorn with bridge and neck; 1928 National Tricone | Coral Sitar, tone is drone level; Gibson Mastertone banjo | none |

The Chime 12-string is a 1966 Rickenbacker 370-12 in the James Tyler
guide and a 1966 Rickenbacker 360-12 in the Variax Standard guide.
**Static.** The other rows agree between the two guides on the
instrument and the pickup position. **Static** from the extracted
guides. Trademark notices in the guides apply to those instrument
names.

Twelve-string behavior is a property of those bank positions. Tuning
records stay six words wide on every model byte. The custom-tuning
instructions say to start from a six-string model, tune to 440 Hz, and
treat the 12th fret as the nut. **Static** in both guides. A factory
program is tied to a 12-string body by its body code and its name, for
example the Chime and Acoustic 12-string positions. There is no
model-byte test that widens the tuning vector. **Static** for the
vector width. Per-program body codes are the asset join in
[the firmware dispatch note](../research/firmware-jtv-dispatch.md), not a per-byte
gate.

Custom 1 is the first knob bank and Custom 2 is the last. Each stores
five models. Both guides say Custom 2 is the only bank pre-loaded with
alternate tunings. **Static** handbook. Which archive slots hold those
tunings was not opened in this pass. **Unverified.**

Pushing the Guitar Model Selector lights its LED and selects the modeled
banks. Pushing it again uses the magnetic pickups. **Static** in both
guides. That push is a hardware toggle. Opcode `0x14`, the host
magnetic-blend edit, writes `Y:0x1541–1542` and does not load
`Y:0x0757`. **Static.** The blend control is in `wb2.xml` as "Magnetics
Blend" with no model-byte test in the paths read here. **Static** for
the widget. Whether every model byte honors the blend is **unverified.**

## String count, string volume, and edits that ignore the model byte

Tuning vectors, the string-level message, and the per-preset string
levels are six values on every byte above. **Static.**

Global String Levels are opcodes `0x54`, `0x56` and `0x57`. The Mac
dialog `StringLevelDlg.xml` labels the six controls Lo E, A, D, G, B
and Hi E, with display limits −18 through 0. None of the `Y:0x0757`
load sites listed below sit in the `0x54` handler. **Static.** The
dialog is family-wide. **Inferred** from the absence of a model test
on the traced path.

The same absence holds for the traced body and pickup catalog. The host
does not filter the 58 `WB2Base.ast` names by model byte in the paths
recorded by the asset join. **Static** as far as that join went.
Per-unit availability of Neutral Body, 89 Neck and 89 Bridge remains
the open item in that join.

Preset volume is host BODY index 9, firmware subtype 8 at `P:0x36D0`
writing `Y:0x1482`. **Static** in the dispatch note. A different
compare, at `P:0x2C36`, also tests the value 8 and reaches `P:0x2DB1`.
That path is a model-byte-3 flag toggle, described below. It is a
different address from the preset-volume write. **Static.**

## Where firmware reads the model byte

The type-0 image contains these twenty loads or stores of `Y:0x0757`.
Handlers that never appear here, including `0x14`, `0x54`, `0x56` and
`0x57`, do not consult the byte. **Static** for this image.

| Site | Static behavior |
| --- | --- |
| `P:0x1575`–`P:0x1597` | Default coefficient address `0x16FF`, read as `x:(r3)`. A matching compare replaces it: byte 2 or 4 → `0x171D`; byte 3 → `0x173B`; byte 5 → `0x1759`; byte 6 → `0x1777`; byte 7 → `0x1795`. Each compare skips its store on a miss, so a later miss does not clear an earlier hit. Outer loop `do #6`, inner loop `do #16`. The field roles are below. |
| `P:0x2504` | One side of the settings compare writes the constant 6, then calls `P:0x27B7` and `P:0x27AA`. |
| `P:0x251D` | The other side copies `Y:0x06E8` into `Y:0x0757`. |
| `P:0x2529` | Bank-directory select, bytes 6 and 7 versus the rest, during that settings path. |
| `P:0x27B7` | Tuning-directory select, above. |
| `P:0x2BD7` | If the byte is 3 and a masked value is `0xFF`, toggles `X:0x146F`, then moves `0x55` and calls onward. |
| `P:0x2C67` | On the value-9 arm, byte 3 clears `X:0x1471`. Any other byte skips that store. |
| `P:0x2D09` | Byte 3 rewrites `X:0x1473` from the current index and `X:0x1471` before the range check. Bytes 6 and 7 change the accepted window to 20 through 59. Other bytes keep 5 through 54. |
| `P:0x2DB1` | On the value-8 arm, byte 3 and payload `0xFF` toggle `X:0x1471`. |
| `P:0x2DE3` | A second byte-3 rewrite of `X:0x1473`, using `X:0x146F`. |
| `P:0x2EE3`, `P:0x2FD7` | If `X:0x146F` is 1 and the byte is 3, the following call is passed 2. Otherwise it is passed 7. |
| `P:0x2F18` | Tuning-offset base: byte 2 or 4 → `0x48`; byte 6 or 7 → `0x90`; otherwise 0. |
| `P:0x3252` | Opcode `0x18` selector `0x55` writes the model byte. |
| `P:0x3AB2` | Bank-directory select. |
| `P:0x4ECE` | A threshold chain on `X:0x0440`. Byte 3 skips the window that other bytes use to store 4 into `X:0x14E5`. |
| `P:0x4F12` | Byte 3 decrements a positive value into `X:0x1502`. Other bytes store the value when it is below 12. The result is capped at 11. |
| `P:0x4FD2` | Byte 3 decrements a positive value into `X:0x14FF`. Byte 1 then stores `11` minus that value. Other bytes store a value below 12. The result is capped at 11. |

The settings compare's two arms are **static**. Which arm means "no
saved settings" is **unverified.** Writing 6 on one arm is not, by
itself, a factory-default identity.

The byte-3 rewrites are the only model-specific position remaps in this
list. **Static.** Reading them as the JTV-59 three-way selector, and
reading the passed constants 2 and 7 as a three-way versus five-way
hardware mode, is **inferred** from the handbook. The sensor that feeds
`X:0x0440` was not identified. **Unverified.**

`P:0x2DB1` is not the preset-volume store. Preset volume stays at
`P:0x36D0`. **Static.**

## Coefficient blocks

These six addresses are firmware per-model coefficient bases. They are
not the host `UpdatePatchStruct` tables. [#504](https://github.com/guirossibrum/VariaxWorkbench/issues/504)
owns that host program math, and it owns the executed Apple and Windows
outputs of the string-level formula below. This section records which
firmware word the guitar MAC multiplies.

The kernel is `P:0x156D`, called from `P:0x0A1E` by
`jsset #0,y:$0002,$156d`, immediately after the call to `P:0x0DE5`.
**Static.** Before the loops it sets `m0` to `0x5F` and copies that to
`m2`, sets `r6` to `0x0824` and `n6` to 2, sets `r2` to `0x0080`, sets
`r3` to `0x16FF` and `n3` to `0xFFFFFC` (−4), then replaces `r3` from
`Y:0x0757` as the table above. **Static.** It does not write `r0`,
`m3` or `m6` before the loops. The function that ends at `P:0x156C`
does write `m3 = 0xFFFFFF`, and it is not this caller. Entry `m3`,
`m6` and `r0` are **unverified.**

The outer loop is `do #6`. The inner loop is `do #16`. After each inner
loop, still inside the outer loop, `lua (r6+5),r6` and `lua (r3+5),r3`
advance to the next group of five words. Six groups cover the 30 words.
**Static.** The 16 inner passes re-read those five words when `(r3)+n3`
is a linear update: four post-increments consume words 0–3, and the
fifth read is `(r3)+n3` with `n3 = −4`, which reads word 4 and returns
`r3` to the group base. Word 4 is an operand. It is not a spare. That
return depends on `m3`, which this function does not set, so the modulo
behavior of the fifth read is **unverified.** The 16 passes advance
`x:(r0)+` and the Y delay line. They are 16 samples, not 16 taps.

Each product uses the registers as they stand at the start of its
instruction. The parallel move updates those registers for the next
instruction. One inner pass consumes the five words as follows:

| Group word | Sign | Multiplied by |
| ---: | --- | --- |
| 0 | + | the Y sample loaded by `y:(r6)+` at `P:0x159F` |
| 1 | + | the Y sample loaded by `y:(r6)-` at `P:0x15A0` |
| 2 | + | the X sample loaded by `x:(r0)+` at `P:0x15A0`. The first product's parallel move stores that prior A into `y0`, and `P:0x15A4` multiplies it |
| 3 | − | the Y sample loaded by `y:(r6)+` at `P:0x15A4` |
| 4 | − | the Y sample loaded by `y:(r6)+` at `P:0x15A5` |

**Static** for the five reads, the signs, and which register feeds each
product. `P:0x15A1` clears B on every pass. `P:0x15A6` writes only `b0`,
from a further Y sample. `addl` at `P:0x15A7` then replaces A with
`2*A + B`. **Static.** The result is stored by `x:(r2)+` at `P:0x15AA`.
`r2` starts at `X:0x0080` and `m2` is `0x5F`, so the 6×16 writes fill a
96-word modulo buffer. **Static.** Which delay-line sample each Y read
hits depends on `m6` and on the running `r6`. `r6` starts at `0x0824`.
`m6` is not set before the loops. The sample index is **unverified.**

The coefficient reads are `x:(r3)`. Opcode `0x7B` at `P:0x36BB` writes
30 decoded words with `move a,x:(r3)+` starting at `X:0x16FF` only. It
does not follow the model-selected pointer. **Static.** The only
P-memory words equal to the six bases are the kernel immediates and
`P:0x36BC = 0x16FF`. Tag 1 and tag 2 contain no word equal to those
bases. **Static.**

`memory_images()` on this archive returns tag 0 (22,521 program words),
tag 1 (832 words) and tag 2 (3,390 words). The bank and tuning
directories on this page are tag 2. All 180 addresses `0x16FF` through
`0x17B2` are present in both tag 1 and tag 2. **Static.** Each hash
below is SHA-256 of 30 words packed big-endian, three bytes per word.
The first table is tag 2. The second table is tag 1. Whether the loader
installs tag 1 into X, and whether any later copy moves the tag-2
blocks into X, was not observed. **Unverified.**
The MAC multiplies whatever is in X at the selected address when the
kernel runs. These hashes do not by themselves say which image that is.

| Base | Bytes | Tag 2 SHA-256 | Tag 2 structure |
| --- | --- | --- | --- |
| `Y:0x16FF` | 0, 1, and every byte other than 2–7 | `5c4c3637551cd3d652d127c66774dae7fc40a528c337fcf74237ebbe9b82bb3f` | no zero words; first words `000062 ffff9c 000066 ffff97` |
| `Y:0x171D` | 2 and 4 | `8fdd5e686e3a619f5c7c3bdcc72fe4ee9ea5ea190ac8a4af875dad502fcd27e6` | no zero words; first words `0000cc ffff2e 0000d8 ffff22` |
| `Y:0x173B` | 3 | `a8ea1bc2bea7dc9c7f2146a359b31929214746612d3aa80bdd861ceb31c95990` | no zero words; first words `0001b0 fffe44 0001c8 fffe2c` |
| `Y:0x1759` | 5 | `c1fdb77f27f772721a81e4b6bdb7ce3007fc7e28861a0c3f6acd073ee90d8c92` | no zero words; first words `0000aa ffff52 0000b2 ffff4a` |
| `Y:0x1777` | 6 | `187345b8cbb6e1bd67a4c2d9bc9dd426a9b2fa349a2280b4054264d5ec825af4` | zeros at indexes 25–29; first words `000154 fffea4 000164 fffe94` |
| `Y:0x1795` | 7 | `4bb52e9b5abedeb98b86fd34b949f1e26013e3b54d3b19fd5bf98e3f640e5314` | zeros at indexes 0–6 |

| Base | Tag 1 SHA-256 | Tag 1 versus tag 2 |
| --- | --- | --- |
| `0x16FF` | `737b0efc9f38ce70618434e6cbd7c0cb222054862225f4f1bb604c881e336225` | 0 of 30 words equal |
| `0x171D` | `e266448f802d4767a4ced37b0b95662ca327026b9bbda82893eeb2f34379da6c` | 0 of 30 words equal |
| `0x173B` | `3de61c910346be10da031305853d5bb8bbac7a05b9b0a1596803d618636a2cf8` | 0 of 30 words equal |
| `0x1759` | `eea1d14812d2029ed73d2923b1fcfe8e7ffacebd1628c9444f522bc28a1d3db8` | 0 of 30 words equal |
| `0x1777` | `d82f27831c03366744642403748f1c47aa10a8d2dbb50152f1186b671f0d3560` | 0 of 30 words equal; no zero words |
| `0x1795` | `79d4619bab1d49f91cc02239e884e83104f63608bea3e5a1598e988132d4a3a0` | 6 of 30 words equal, all of them zeros, at indexes 0, 1, 3, 4, 5 and 6. Tag 1 zeros are indexes 0, 1, 3, 4, 5, 6, 8, 9, 10, 11, 13 and 14 |

**Static.** On tag 2, every word at the first five bases has absolute
signed value below `0x10000`. Tag 2 at `0x1795` has that property for
the seven leading zeros only. Tag 1 has no such word at the first five
bases. **Static.** Those zero positions describe the loader images.
They are not a claim that the MAC skips a string.

Bytes 2 and 4 share one address. Bytes 6 and 7 do not. Bytes 0 and 1
share the default address. Byte 3 has its own address. An earlier
dispatch sentence that named distinct sets only for bytes 5, 6 and 7,
plus one shared set for bytes 2 and 4, under-counts this image. This
page is the correction. The dispatch page was left unchanged.

## SR250 and SR270

Byte 6 is SR270 and byte 7 is SR250 in both hosts' Device Info and
backup strings. They share image id 5, the Shuriken knob-name table,
the Shuriken bank directory and the Shuriken tuning directory.
**Static.** The only compare of `Y:0x0757` that stores a different
address for byte 6 than for byte 7 is the coefficient pointer:
`P:0x1592` stores `0x1777` and `P:0x1597` stores `0x1795`. **Static.**

These compares of the same model byte take one shared branch for 6 and 7:

| Site | Shared result |
| --- | --- |
| `P:0x252B`, `P:0x252D` | bank directory `Y:0x1BC1` |
| `P:0x27C3`, `P:0x27C5` | tuning offset `0x90`, names at `Y:0x1AF0` |
| `P:0x2D2E`, `P:0x2D30` | selection window 20 through 59 |
| `P:0x2F23`, `P:0x2F25` | tuning offset `0x90` |
| `P:0x3AB4`, `P:0x3AB6` | bank directory `Y:0x1BC1` |

**Static.** A search of the other short compares against 6 or 7
(`P:0x31FC`, `P:0x363F`, `P:0x375C`, `P:0x3763`, `P:0x3A09`, `P:0x3B4B`,
`P:0x3F26`) does not find a load of `Y:0x0757` at those sites. They are
a family-byte test, an opcode `0x75` bound, opcode `0x7F` subtypes, a
nibble counter, a loop count, and a compare of `Y:0x14FD`. **Static**
for the operands in those windows. `P:0x4458` and `P:0x449B` compare
`X:0x044B` with 60. They are not a model split and not the packed
programs. **Static.**

The two coefficient images differ on both loader tags, as the hashes
above. What that difference sounds like is **unverified.** No Shuriken
Pilot's Guide is in `vendor/manuals/`. The settings arm that writes the
constant 6 into the model byte is not a factory identity. **Static**
for the store, **unverified** for which arm means "no saved settings."

## Factory programs in the one image

The archive's 60 named slots, five per group:

| Slots | Names |
| --- | --- |
| 0–4 | JazzBox-5, Reso-2, Acoustic-5, Spank-2, Lester-1 |
| 5–9 | T-Model-5 through T-Model-1 |
| 10–14 | Spank-5 through Spank-1 |
| 15–19 | Lester-5 through Lester-1 |
| 20–24 | Special-5 through Special-1 |
| 25–29 | R-Billy-5 through R-Billy-1 |
| 30–34 | Chime-5 through Chime-1 |
| 35–39 | Semi-5 through Semi-1 |
| 40–44 | JazzBox-5 through JazzBox-1 |
| 45–49 | Acoustic-5 through Acoustic-1 |
| 50–54 | Reso-5 through Reso-1 |
| 55–59 | Reso-5, Open C, Open D, Open A, Spank-1 |

Identical-program groups in the index: slots `[0, 40]`, `[1, 53]`,
`[2, 45]`, `[3, 13]`, `[4, 19]`, `[14, 59]`, `[50, 55]`. **Static.**
The names are the classic banks. The image is the one installed for
product `0x00070005`. **Inferred:** a Shuriken, a Standard and a JTV
that still hold this image share these factory bytes, and the model
byte only selects directories and coefficient bases at runtime. A unit
whose flash was later rewritten is **unverified.** The 60 slot names include Spank, Lester, Special, R-Billy, Chime,
Semi, Jazzbox and Reso. The Shuriken host bank list does not.
**Static.**

Five further programs sit outside the 60-slot stride, at type-1 offsets
`0x3C000`, `0x3CCCC`, `0x3D998`, `0x3E664` and `0x3F330`: `89-NECK`,
`89-NECK TAP`, `89-BRDG/NECK`, `89-BRIDGE TAP`, `89-Bridge`. **Static**
in the index. Ordinary body and pickup words in those packed programs
are zero, so the names alone do not identify a pickup code.

No program-apply path forms type-1 offset `0x3C000`. The flash address
helper `P:0x2914` is `move #$040000,b0` then `mac +y1,#12,b`, so the
address is `0x040000 + (index << 12)`. **Static.** Its only callers are
`P:0x54B4` and `P:0x39C6`. **Static.** `P:0x54AC` saves the index, and
when the index is above 59 it subtracts 55 before that call. Index 60
becomes 5. The four callers of `P:0x54AC` are `P:0x2B34`, `P:0x2D7F`,
`P:0x2D9E` and `P:0x2E21`. The selection window at `P:0x2D43` does
branch to `P:0x2D9E` when the index is 60 or more, and that call still
goes through the subtract. **Static.** Opcode `0x61` at `P:0x35C2`
compares the slot with 60 and skips the sector write when the slot is
not below 60. **Static.**

Opcode `0x21` at `P:0x3329` calls `P:0x399D` with the slot unadjusted.
Inside that reader, `0xCCC` and `0xCCB` clamp the two window bounds to
at most `0xCCB`, and `0xCCC` is also passed as its own word. Those
constants are not a stride between the five programs. The slot is then
passed to `P:0x2914` with no compare against 60. **Static.** Slot 60
is the only index whose sector base is `0x040000 + (60 << 12) =
0x07C000`. That is the flash address of type-1 offset `0x3C000` when
the type-1 region is based at `0x040000`. **Inferred** from those two
addresses. Slots 61–64 are `0x1000` apart and do not equal `0x3CCCC`,
`0x3D998`, `0x3E664` or `0x3F330`. The `0x21` path reads a byte window.
It does not choose a model. No compare of `Y:0x0757` selects among the
five names. P memory contains no word `0x3C000` or `0x07C000`.
**Static.** Runtime selection of the five as models remains
**unverified.**

## String-level math

This is the global string-level encoder, not a per-model control. It is
included because [#503](https://github.com/guirossibrum/VariaxWorkbench/issues/503)
requires the OS math for each layer, and this is the transcendental
path those controls use.

Mac `GlobalStringLevelToFractionalVXWORD` at `0x10003046c` (104 bytes,
SHA-256
`a62a1d5b3aaf2ccc3bf6ad57273171cd853e5db363299b50e8a5faf5528c7eed`):

1. `cvtss2sd` of the binary32 dB input.
2. `divsd` by the binary64 immediate 20.0 at `0x1000e9e48`.
3. `movsd` of the binary64 immediate 10.0 at `0x1000e9e50`.
4. Call the `pow` stub at `0x1000d21ba`.
5. `cvtsd2ss`.
6. `minss` with binary32 1.0 at `0x1000e83f0`.
7. `maxss` with binary32 −1.0 at `0x1000e83fc`.
8. `ucomiss` against zero. The following scale adds the double at
   `0x1000e9eb0` when the result is non-negative, and the next double
   when it is negative. Those doubles are `+0.5` and `−0.5`.
9. `cvtss2sd`, `mulsd` by binary64 8,388,607.0 at `0x1000e9e38`,
   `addsd` of the selected half, `cvttsd2si`, `and` with `0xFFFFFF`.

**Static** instructions and immediates. The stub's target is the
process `pow`. Which libm that is when the app runs was not executed.
**Unverified** as a vendor output.

The inverse, `FractionalVXWORDToGlobalStringLevel` at `0x100030431`
(59 bytes, SHA-256
`f0d8b943fc34f6bcf701fc8640f3baddc80eba34fb8ada2233e2bac3b6ee20c0`),
sign-extends a word whose bit 23 is set, divides by 8,388,607.0, rounds
through binary32, calls `log10`, multiplies by 20.0, and returns a
binary32 dB value. **Static.** The `0x57` callback stores 0.0 when the
six nibbles are zero. Otherwise it keeps the converted value only when
it lies in −18 through 0 inclusive, and stores 0.0 outside that
interval. **Static** at `0x100013676`. The binary32 immediate −18.0
occurs in the Mac image.

`SetGlobalStringLevels` (`0x100015566`) nibble-encodes six words, low
nibble first, in a 44-byte `0x54` frame. A six-byte encode that compares
equal to zero is replaced with `0F 0F 0F 0F 0F 07`. **Static.** The
firmware nibble decoder reads that sentinel as `0x7FFFFF`. **Static** in
the dispatch note.

Windows inlines the forward conversion in the nibble-packing loop at
`0x40c862`:

1. `flds` of the dB value, `fdivl` by binary64 20.0 at `0x4f1278`.
2. `fldl` of binary64 10.0 at `0x4f1270`, `fxch`, call `0x4ba790`.
3. `fstps` / `flds`, so the power result is rounded to binary32.
4. Compare with 1.0. The greater-than arm replaces the value with 1.0.
5. On that arm, multiply by 8,388,607.0 at `0x4f1248`, add `+0.5` at
   `0x4f11e8`, set x87 rounding control by OR with `0x0C00`, `fistpll`,
   and mask with `0xFFFFFF`.
6. Pack the 24-bit word into six low-nibble-first bytes.

**Static.** The call target is **inferred** to be `pow` because the
immediates and the order match the Mac encoder. The not-greater arm at
`0x40ca0d` was not transcribed instruction by instruction. The −18.0
binary32 immediate at `0x4f12d4` has its only xref in this function.
**Static.** Windows zero-word substitution was not re-derived in this
window. **Unverified** on Windows.

A second Windows function at `0x404c20` multiplies the power by the
binary64 immediate 0.0625 before its unity compare. That function is a
different converter. It is not the loop that nibble-packs at `0x40c862`.
**Static.**

Platform difference that is static from the instructions: Mac divides
and calls `pow` in scalar SSE binary64. Windows divides on the x87
stack and stores the power result as binary32 before scaling. Both
final conversions truncate toward zero. The vendor processes were not
run, so no byte-for-byte output of Apple libm against the Windows CRT
was captured. **Unverified** as executed output.

An independent CPython `math.pow` evaluation of the Mac order, for
integer dB inputs, produced these 24-bit words. Label: **CPython,
pending [#504](https://github.com/guirossibrum/VariaxWorkbench/issues/504).**
These vectors are not Workbench HD output, not Apple libm output, and
not Microsoft CRT output. [#504](https://github.com/guirossibrum/VariaxWorkbench/issues/504)
owns the executed Apple and Windows results of this formula.

| dB | Binary32 power after the documented narrowing | 24-bit word |
| ---: | --- | --- |
| 0 | `0x3f800000` | `0x7fffff` |
| −1 | `0x3f642905` | `0x721482` |
| −6 | `0x3f004dce` | `0x4026e6` |
| −12 | `0x3e809bcc` | `0x2026f3` |
| −18 | `0x3e00e9f9` | `0x101d3f` |

Inside the dialog's −18 through 0 range these words are nonzero, so the
Mac zero-word sentinel does not replace them. **Inferred** from the
formula and the sentinel test. A value near −144 dB is what rounds to a
zero word under this scale. That input is outside the dialog range.

## Mismatches

1. **Byte 0 versus byte 3.** Both are labeled JTV-59 by Device Info and
   by the Mac backup switch, and both use the classic host knob names,
   the classic bank names, and Mac image 1. Firmware puts byte 0 on the
   middle tuning directory and the default coefficient block. Byte 3
   uses the classic tuning directory, its own coefficient block, and
   the only selector remaps. **Static.** Which guitar reports which
   byte is **unverified.**

2. **Host seed versus firmware for three classic tunings.** `BLUES G`,
   `RESO G` and `OPEN A` do not match the firmware integers in stored
   order or reversed. The other eight classic rows match when reversed.
   The same 66 bytes are in the Windows EXE. **Static.** A commit
   encodes the seed only while the modified flag is clear and no
   successful `0x1B` has replaced the stored copy. That commit writes
   host rows 7, 8 and 9 as firmware selectors 8, 9 and 10. Until then
   those selectors keep the directory integers. Connecting, and opening
   the tuning dialog, request the guitar's words. They do not send the
   seed. The vectors are in "What a tuning commit sends".

3. **Spelling.** Firmware `HALF DOWN`, `ONE DOWN`, `TWO DOWN`, `BLUES`
   and `RESO` are the host strings `1/2 DOWN`, `1 DOWN`, `2 DOWN`,
   `BLUES G` and `RESO G`. The pitches for those rows agree, except the
   three seed rows above and the handbook line below. **Static.**

4. **JTV-89 DROP Db in Rev F.** Page 13 prints the JTV-59/69 line as
   `Db Ab Db Gb Bb Eb` and the JTV-89/89F line as `Db Ab Eb Gb Bb Eb`.
   The rendered page shows that third-note difference. Firmware DROP Db
   in both the classic and the middle directory is
   `-1 -1 -1 -1 -1 -3`, which is `Db Ab Db Gb Bb Eb` low to high.
   **Static.** The printed JTV-89 third note does not match the
   firmware integer. The Variax Standard guide prints the firmware
   pitches. A seed commit of host row 3 writes selector 4 with the
   reversed integers. Neither vector contains the printed third note
   `Eb`. That printed note is a guide discrepancy, not a wire value.

5. **Shuriken has no local manual.** The byte-6 versus byte-7
   classification is in "SR250 and SR270": the hosts and the firmware
   share banks, tunings, knob names and image id 5, and they split the
   display string, the backup label and the coefficient address.
   **Static.** The physical knob legend, whether the twelve-string
   positions are fitted, and the sound of the two coefficient images
   are **unverified.**

6. **Twelve host banks, twenty-two firmware names.** The extra firmware
   names are the `U-` copies, and on the Shuriken directory also
   `CUSTOM 1` and `CUSTOM 2` at entries 12 and 13. **Static.**

7. **One factory image, two bank vocabularies.** The 60 slot names are
   the classic banks, including programs a Shuriken bank list does not
   name. **Static.**

8. **Packed `89` programs** are outside slots 0–59. No program-apply
   path forms type-1 offset `0x3C000`. Opcode `0x21` slot 60 is a
   byte-window read whose sector base equals the first program only.
   Selecting the five as models is **unverified.**

## What would close the remaining rows

- An owner read of opcode `0x18` selector 0 on one guitar of each
  labeled model, especially both JTV-59 variants. That distinguishes
  byte 0 from byte 3. Firmware and both hosts still do not settle it.
- A Shuriken Pilot's Guide, or the same read, for the physical knob
  legend and for whether the twelve-string positions are fitted. The
  sound of the two coefficient images was not measured.
- Execution of the pinned `pow` sequence under the original macOS and
  Windows C runtimes. That comparison belongs to
  [#504](https://github.com/guirossibrum/VariaxWorkbench/issues/504).
  The table on this page is CPython, pending #504.
- Whether loader tag 1 is installed into X, and whether any later copy
  moves the tag-2 coefficient blocks into X. The kernel reads
  `x:(r3)`. Entry `m3`, `m6` and `r0` were not established, so the
  modulo behavior of the fifth coefficient read and of the delay line
  stays open. The five word roles in the instruction stream are above.
- A path, outside the handlers searched here, that selects the five
  packed `89` programs as models. None of the program-apply calls forms
  their type-1 offsets.
- Which physical string is tuning slot 0. The Strings panel and the
  Drop D alignment disagree.

## Reproduction

Offline. These commands print check lines, hashes and disassembly.
They do not print firmware words or decompiled vendor code. Paths are
the local checkout.

```sh
python3 scripts/map_jtv_programs.py /path/to/TylerVariax_2.23.vxf \
  --check research/jtv-223-programs.json

sha256sum "/path/to/Workbench HD" "/path/to/Workbench HD.exe" \
  "/path/to/James Tyler Variax Pilot's Guide.pdf" \
  "/path/to/Variax Standard Pilot's Guide.pdf"

llvm-objdump -d --start-address=0x10003046c --stop-address=0x1000304d4 \
  "/path/to/Workbench HD"
llvm-objdump -d --start-address=0x40c850 --stop-address=0x40c920 \
  "/path/to/Workbench HD.exe"
llvm-objdump -d --start-address=0x4202c0 --stop-address=0x420360 \
  "/path/to/Workbench HD.exe"
```

The firmware side of the directory and coefficient pins is
`scripts/map_jtv_programs.py` together with `memory_images()` in
`scripts/map_jtv_dispatch.py`, applied to the archive whose SHA-256 is
above. The coefficient hashes are SHA-256 over each 30-word base packed
big-endian, three bytes per word. The first hash table is loader tag 2.
The second is loader tag 1 at the same addresses.

## App status

No Rust type in this repository implements this matrix. Catalogue
entries stay catalogue entries. CLI parity does not arise until a
later implementation issue under [#476](https://github.com/guirossibrum/VariaxWorkbench/issues/476).
Hardware gates are unchanged. Nothing here authorizes a device run.
