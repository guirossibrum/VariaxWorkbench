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

The [program index](../research/jtv-223-programs.json) check passed:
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

| Byte | Mac and Windows Device Info label | Mac backup label, when the backup flag is set and a guitar id is present | Knob-name table | Bank-name table | Firmware tuning directory | Firmware bank directory | Coefficient base | Mac image id | Byte-3 selector remap |
| ---: | --- | --- | --- | --- | --- | --- | --- | ---: | --- |
| 0 | append ` (JTV-59)` | `JTV-59` | classic | classic | middle | classic | `Y:0x16FF` | 1, the default | no |
| 1 | append ` (JTV-69)` | `JTV-69` | classic | classic | classic | classic | `Y:0x16FF` | 2 | no |
| 2 | append ` (JTV-89)` | `JTV-89` | JTV-89 | classic | middle | classic | `Y:0x171D` | 3 | no |
| 3 | append ` (JTV-59)` | `JTV-59` | classic | classic | classic | classic | `Y:0x173B` | 1 | yes |
| 4 | append ` (JTV-89F)` | `JTV-89F` | JTV-89 | classic | middle | classic | `Y:0x171D` | 3 | no |
| 5 | replace with `Variax Standard` | `Variax Std` | classic | classic | classic | classic | `Y:0x1759` | 4 | no |
| 6 | replace with `Shuriken Variax SR270` | `Shuriken Variax SR270` | Shuriken | Shuriken | Shuriken | Shuriken | `Y:0x1777` | 5 | no |
| 7 | replace with `Shuriken Variax SR250` | `Shuriken Variax SR250` | Shuriken | Shuriken | Shuriken | Shuriken | `Y:0x1795` | 5 | no |
| other | append ` (JTV-59)` | `JTV-59` | classic | classic | middle | classic | `Y:0x16FF` | 1 | no |

Device Info is **static** on both executables. Mac `SetWidgets`
`0x10003b7ae` appends or replaces under product `0x00070005`. Windows
`0x4202dc` compares the product with `0x00070005`, subtracts one from the
model byte, and dispatches a 7-entry jump table at `0x420538`. Bytes 1, 2
and 4 append ` (JTV-69)`, ` (JTV-89)` and ` (JTV-89F)`. Byte 3 is an
explicit jump to the same append as the out-of-range path, ` (JTV-59)`.
Bytes 5, 6 and 7 call a different string function with `Variax Standard`,
`Shuriken Variax SR270` and `Shuriken Variax SR250`. **Static.**

The Mac image ids are the seven little-endian ints at `0x1000ea2e0`:
`2, 3, 1, 3, 4, 5, 5`, indexed by `byte - 1` for bytes 1 through 7. Byte 0
keeps the default image value 1. **Static.** The same 28 bytes are absent
from the Windows image. What either integer draws is **unverified.**

The Mac backup labels are **static** in `BackupGuitarPresets`
`0x100033936`. The function does not test product `0x00070005` in the
switch that was read. A cleared backup flag forces the label `User`. A set
flag with guitar id `-1` leaves `JTV`. Otherwise the switch above applies.
The filename format is
`%s Backup %s-%02d-%d %d.%02d.%02d%s.bun`. **Static.** The Windows backup
switch was not traced. The string `Variax Std` is present in that EXE.
**Unverified** as Windows control flow.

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
and reads the live model byte. **Static.** A connected guitar's `0x1B`
reply copies `0x48` bytes from frame offset 8 over the host tuning
record (`SysExCallback` `0x100013676`). **Static.** The seed is what the
object holds before that read.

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
[the firmware dispatch note](firmware-jtv-dispatch.md), not a per-byte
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
| `P:0x1575`–`P:0x1597` | Default coefficient pointer `Y:0x16FF`. A matching compare replaces it: byte 2 or 4 → `Y:0x171D`; byte 3 → `Y:0x173B`; byte 5 → `Y:0x1759`; byte 6 → `Y:0x1777`; byte 7 → `Y:0x1795`. Each compare skips its store on a miss, so a later miss does not clear an earlier hit. Outer loop `do #6`, inner loop `do #16`. |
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

The six bases are `0x1E` words apart. The 30 words at each base, packed
as big-endian 24-bit words, are pairwise distinct. **Static.**

| Base | Bytes | SHA-256 of the 30 words | First words |
| --- | --- | --- | --- |
| `Y:0x16FF` | 0, 1, and every byte other than 2–7 | `5c4c3637551cd3d652d127c66774dae7fc40a528c337fcf74237ebbe9b82bb3f` | `000062 ffff9c 000066 ffff97` |
| `Y:0x171D` | 2 and 4 | `8fdd5e686e3a619f5c7c3bdcc72fe4ee9ea5ea190ac8a4af875dad502fcd27e6` | `0000cc ffff2e 0000d8 ffff22` |
| `Y:0x173B` | 3 | `a8ea1bc2bea7dc9c7f2146a359b31929214746612d3aa80bdd861ceb31c95990` | `0001b0 fffe44 0001c8 fffe2c` |
| `Y:0x1759` | 5 | `c1fdb77f27f772721a81e4b6bdb7ce3007fc7e28861a0c3f6acd073ee90d8c92` | `0000aa ffff52 0000b2 ffff4a` |
| `Y:0x1777` | 6 | `187345b8cbb6e1bd67a4c2d9bc9dd426a9b2fa349a2280b4054264d5ec825af4` | `000154 fffea4 000164 fffe94` |
| `Y:0x1795` | 7 | `4bb52e9b5abedeb98b86fd34b949f1e26013e3b54d3b19fd5bf98e3f640e5314` | seven leading zero words, then nonzero words |

SR250's block is a distinct set whose first seven words are zero.
The remaining words are nonzero. **Static.** What any of the 30 words
changes in the MAC is **unverified.**

Bytes 2 and 4 share one block. Bytes 6 and 7 do not. Bytes 0 and 1
share the default block. Byte 3 has its own block. An earlier dispatch
sentence that named distinct sets only for bytes 5, 6 and 7, plus one
shared set for bytes 2 and 4, under-counts this image. This page is the
correction. The dispatch page was left unchanged.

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
in the index. Their runtime selection on a JTV-89 or JTV-89F is
**unverified.** Ordinary body and pickup words in those packed programs
are zero, so the names alone do not identify a pickup code.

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
integer dB inputs, produced these 24-bit words. This is not a Workbench
HD output and not an Apple or Microsoft libm output.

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
   `RESO G` and `OPEN A` in `defaultAltTunings` do not match the
   firmware integers in stored order or reversed. The other eight
   classic rows match when reversed. The same 66 bytes are in the
   Windows EXE. **Static.** The factory guitar tuning is the firmware
   directory. **Static** integers, **inferred** as what a `0x1B` read
   installs.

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
   pitches.

5. **Shuriken has no local manual.** Host and firmware names and
   offsets are **static**. The physical knob legend, the twelve-string
   question, and any SR250 versus SR270 difference beyond the
   coefficient block and the display string are **unverified.**

6. **Twelve host banks, twenty-two firmware names.** The extra firmware
   names are the `U-` copies, and on the Shuriken directory also
   `CUSTOM 1` and `CUSTOM 2` at entries 12 and 13. **Static.**

7. **One factory image, two bank vocabularies.** The 60 slot names are
   the classic banks, including programs a Shuriken bank list does not
   name. **Static.**

8. **Packed `89` programs** are outside slots 0–59. Selecting them from
   the model knob is **unverified.**

## What would close the remaining rows

- An owner read of opcode `0x18` selector 0 on one guitar of each
  labeled model, especially both JTV-59 variants. That distinguishes
  byte 0 from byte 3.
- A Shuriken Pilot's Guide, or the same read plus the `0x1B` tuning
  reply, for SR250 and SR270.
- A host trace that names the Windows image-id integers, and a trace of
  the Windows backup switch.
- Execution of the pinned `pow` sequence under the original macOS and
  Windows C runtimes, compared with one Rust implementation on Linux,
  macOS and Windows. This page pins the immediates and the operation
  order. It does not record those outputs.
- A field map of the 30-word coefficient blocks, and a trace of which
  message selects the five packed `89` programs.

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
above. The coefficient block hashes are SHA-256 over each 30-word base
packed big-endian, three bytes per word.

## App status

No Rust type in this repository implements this matrix. Catalogue
entries stay catalogue entries. CLI parity does not arise until a
later implementation issue under [#476](https://github.com/guirossibrum/VariaxWorkbench/issues/476).
Hardware gates are unchanged. Nothing here authorizes a device run.
