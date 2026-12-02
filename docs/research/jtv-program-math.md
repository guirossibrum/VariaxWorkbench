# Tyler Variax program math

Issue [#504](https://github.com/guirossibrum/VariaxWorkbench/issues/504).
A stored JTV, Standard or Shuriken program is 3,276 bytes, which is 1,092
little-endian 24-bit words. Workbench HD 2.15 builds that image by copying
host assets and encoding a small parameter set. It does not run the
Workbench 1.75 coefficient engine in
[the coefficient-engine plan](coefficient-engine-plan.md). The 6,176-word
acoustic FIR tables live in firmware type 2, outside the program, and the
program only stores the selector that chooses one of them. See
[the 2.23 dispatch audit](firmware-jtv-dispatch.md).

Evidence labels used below:

- **Static.** Read from the Workbench HD 2.15 Mach-O or PE32, or from a local file comparison that does not execute vendor code.
- **Emulated.** Original Mac or Windows instructions ran under Unicorn and were compared with the formulas in this note.
- **Inferred.** The bytes force a narrow explanation, and the writer itself was not recovered.
- **Unverified.** Named here with the observation that would settle it.

No claim below is a physical device observation. The owner has none of these
guitars, and this pass did not open USB, MIDI or audio.

## Where the 1,092 words come from

**Static.** `WB2Preset::UpdatePatchStruct` copies one 4,368-byte body asset
(`0x1110` bytes, the whole patch struct), overlays three 120-byte pickup
assets, then writes the preset parameters. The same writer map applies to
every one of the 60 factory presets inside each of two classes. Fifty-six
presets take the 12-string default. The other four do not. Those four are
the only factory presets with pitch FX enabled, and their body assets
already contain the flag `0x80010` in word 1: Chime-4 and Chime-2 use
Chime FullCircle-12, Acoustic-4 uses Acoustic G12, and Acoustic-2 uses
Acoustic D12. The flag test runs when the body is copied, before the pitch
parameter edits word 1. Both classes sum to 1,092 words.

| Source, with the 12-string overlay | Words | Source, when the body already has `0x80010` |
| --- | ---: | --- |
| Body asset | 871 | Body asset, 937 words |
| Compiled 12-string EQ default, words 686–751 | 66 | Those 66 words stay in the body asset |
| Three pickup assets | 90 | 90 |
| Encoded parameters | 59 | 59 |
| Program name, words 851–856 | 6 | 6 |

**Static.** The pickup record is 30 words. Word 0 is stored at program words
905, 906 and 907. The other 29 words are stored at 911, 940 and 969. The
body catalog code is the little-endian word at decoded byte `0x10B4`, which
is program word 1069. Host model ids `0x03100100`–`0x03100117` are one-to-one
with those firmware codes across the 24 bodies. `WB2Base.ast` holds 58 raw
models, 24 bodies and 34 pickups, with encryption and compression flags clear.
Every asset `uint32` in that catalog fits in 24 bits, so the low-24-bit device
packing drops no bits on these files. The full range list, the parameter
tables and the payload hashes are in
[research/jtv-math-word-map.json](../../research/jtv-math-word-map.json).

**Static.** The acoustic marker is word 613 (`Y:0x137C`, byte `0x72F`) and
the selector is word 614 (`Y:0x137D`). Both words are body-asset copies. No
parameter writes them. In the 60 factory presets the marker `0x100001` occurs
on six programs, and both words match firmware 2.23 on all six:

| Sector | Name | Selector |
| ---: | --- | ---: |
| 2 and 45 | Acoustic-5 | 5 |
| 46 | Acoustic-4 | 4 |
| 47 | Acoustic-3 | 3 |
| 48 | Acoustic-2 | 2 |
| 49 | Acoustic-1 | 1 |

**Static.** The firmware apply path then copies 386 groups of 16 words from
type-2 blocks 1–5. Those 6,176 words are not inside the 3,276-byte program.
[The dispatch audit](firmware-jtv-dispatch.md#stored-programs-and-tables)
already matches type-2 record words 1–13 to words 37–49 of the acoustic
programs in sectors 45–49. This pass agrees with that split: after the image
substitutions below, all six acoustic programs match the host render, so
those words are the body asset rather than a second host computation.

**Static.** Per-model alternate-tuning names and the six-semitone directories
live in firmware at `Y:0x07DA` and `Y:0x19C4`, not in the 3,276-byte program.
The program stores the preset's own offsets. The host pitch quantizer divides
by 12 and scales by 8,388,607. The firmware directory uses the scale
`12 / 2^23`. A stored program is not a copy of that directory. Which physical
guitar (JTV-59, JTV-69, JTV-89, JTV-89F, Standard, Shuriken) may load which
model is not established by the asset names. The bank-directory branch for
configuration values 6 and 7 is the firmware path at `P:0x3AB0`.

## Parameter encodings

**Static.** Parameter tables are compiled into the x86-64 executable as
32-byte entries. The conversion kind that applies to a parameter is the kind
field of the next entry. The assembler loads it with
`movl 0x20(%rax,%rcx), %eax` where `rcx` is the parameter index shifted left
by 5. In the word-map JSON, `conversion_of_previous` is that next-entry kind.
A null value means the kind is not one of the four fractional kinds, so a
float parameter uses the VXFLOAT bit repack. Integer parameters are stored
as the low 24 bits of the bundle value.

| Group | Words written | Conversion |
| --- | --- | --- |
| Body 0 | replaces the whole asset | model id |
| Body 1, 2, 3, 4, 7, 8 | 1000, 1001, 1002, 1003, 1005, 999 | integer |
| Body 5 and 6 | word 36, low byte then bit 8 | tone byte, then gate |
| Body 9 | 875 | preset volume |
| Body 10 | 1067, and `scalar(1-f)` at 1066 | scalar |
| Pickup 0 | 905 + index, then 29 words | asset replace |
| Pickup 1 | 998 | enable mask, in order PUP1, PUP2, PUP3 |
| Pickup 2 and 3 | 1011/1017, 1013/1019, 1015/1021, each a pair | VXFLOAT |
| Pickup 4 | 771, 772, 773 | pickup gain |
| String 0–5 | 1059–1064 | scalar |
| Alternate tuning 0 | 1058 | integer selector |
| Alternate tuning 1–6 | 1052–1057 | pitch |
| Pitch FX 0 | word 1, OR or clear `0x80010` | enable |
| Pitch FX 1–6 | 680–685 | pitch |
| Pitch FX 7–12 | 758–763, and `scalar(1-f)` at 752–757 | scalar |
| System 0 | 1091 | integer from the bundle, not a computed sum |
| Name | 851–856, after the groups | 18 bytes, reversed inside each word |

**Static.** Body parameters 5 and 6 share word 36. Parameter 5 writes
`trunc(float32(f * 255 + 0.5))` into the low byte. The Mach-O constants at
the two load sites are 255.0 and 0.5. Parameter 6 then either ORs `0x1FF`
when the gate is 0, or clears bit 8 when the gate is nonzero. Parameter 5
runs first. The global string level at `Y:0x0699` is outside the 1,092-word
program. Its converter is a different function and is not part of this image.

**Static.** Pickup enables are rewritten in group order. The stored selector
is passed through the swap of codes 3 and 4, the selected bit is set or
cleared, an all-three mask of 7 collapses to `(index != 0) * 3 + 3`, and the
swap is applied again. The host zeros word 998 before the pickup groups.
With PUP1 then PUP2 then PUP3, all three enabled stores 6.

## Conversions and OS math

**Emulated.** The fractional quantizer clamps a float32 to [-1, 1], multiplies
by 8,388,607, adds +0.5 or −0.5, truncates toward zero, and keeps 24 bits.
Pitch divides the float32 by 12 before that quantizer. Pickup gain is
`pow(10, x/20) * 0.0625`, rounded back to float32, then quantized. Preset
volume is the same with `* 0.5`. VXFLOAT is a bit repack: the exponent word
is the IEEE exponent plus one, and the next word is the packed mantissa.
Zero stays (0, 0). Integer, VXFLOAT, scalar and pitch do not call `libm`.
On the program path, `pow` is used only by pickup gain and preset volume.

**Emulated.** The original Mac SSE converters were executed with Unicorn at
MXCSR `0x1F80`: scalar `0x1000301DD`, pitch `0x10003024E`, pickup gain
`0x100030312`, preset volume `0x1000303C1`, VXFLOAT `0x100030114`. For the
factory floats, the `pow` stub is hooked to the scalar body of the Apple
`libsystem_m` described below. `log10` is not called. The Apple 88.3.9 image
in [the Apple math note](apple-tiger-math.md) is an i386 slice for the
Workbench 1.75 coefficient library. It is the wrong ABI for this x86-64
executable, and it was not used.

**Emulated.** The original Windows x87 converters were executed with Unicorn
from the PE32 image, control word `0x027F`: scalar `0x404A70`, pitch
`0x404B10`, pickup gain `0x404C20`, preset volume `0x404CF0`, VXFLOAT
`0x4049B0`. The on-disk image leaves `0x525198` and `0x5252A0` in the
uninitialized tail of `.data`. Startup calls `IsProcessorFeaturePresent(10)`
(`PF_XMMI64_INSTRUCTIONS_AVAILABLE`) and stores EAX in both flags. With the
flags set to 1, MXCSR masked by `0x7F80` equal to `0x1F80`, and the x87
control word's low 7 bits equal to `0x7F`, `pow` is the SSE body at
`0x4C47C0` and the final truncation is `cvttsd2si`. The `fyl2x` body is the
fallback taken only when the pow flag is zero. The UI sweep runs both.

**Emulated.** On every distinct factory float those converters see, Mac,
Windows and the formulas above returned the same word:

| Conversion | Distinct factory floats | Mac mismatches | Windows mismatches | Calls `pow` |
| --- | ---: | ---: | ---: | --- |
| Scalar | 149 | 0 | 0 | no |
| Pitch | 16 | 0 | 0 | no |
| Pickup gain | 1 | 0 | 0 | yes |
| Preset volume | 1 | 0 | 0 | yes |
| VXFLOAT | 149 | 0 | 0 | no |

**Emulated.** Pickup Level and Preset Volume are integer widget grids passed
through the original `XGWidget::LinearCurve` at `0x1000bc568`. Pickup Level
runs from widget −180 to 60 (241 values, parameter −18 to 6). Preset Volume
runs from widget −200 to 60 (261 values, parameter −20 to 6). The forward
curve is `divss` of those integers. Each of the 502 results calls `pow` once
inside the original gain or volume converter. The Apple image is the
`__TEXT` of `/usr/lib/system/libsystem_m.dylib` from the macOS 27.2.1
(build 26B131) Rosetta `dyld_shared_cache_x86_64.06`, unslid
`0x7ffe1e566000`, SHA-256
`782b42c65919bc3b3de7878ad50ba5ea4a718378ade8efabe93f3b19c2ed2b72`.
Its resolver tests bit `0x10` of the byte at comm-page `0x7fffffe00023`.
Clear selects the scalar body at text+`0x16350`, which Unicorn executes.
Set selects the FMA body at text+`0x15ea0`. Unicorn 2.1.4 rejects that
body's `vfma` and `vfmsub` instructions, so those original bytes were
executed by mapping the text at `0x7ffe1e566000` and calling the entry.
No Mac OS X 10.8 x86-64 `libsystem` was local. This image is the current
Rosetta `libm`, not the 10.8-era `libm`. What would settle the 10.8
question is an x86-64 `libsystem_m` from OS X 10.8 or 10.9.

**Emulated.** On all 502 inputs the 24-bit words agree across the Apple
scalar body, the Apple FMA body, glibc `pow`, Windows SSE `pow`, the Windows
`fyl2x` fallback, and Rust `libm` 0.2.16 `f64` `pow` built with
`force-soft-floats` (`audit_rust_math` operation 6). That Rust function is
the result that matches. The doubles are not all bit-identical. Apple and
glibc differ by one ULP on one input, Preset Volume widget 46, whose
LinearCurve exponent is the float64 `0.22999992370605468`. Rust `libm`
differs from glibc by at most one ULP on 37 inputs. None of those gaps
changes a 24-bit word. `log10` remains off the program path.

**Static.** The Mach-O bind table has six libSystem math stubs. The call
counts in the text segment are `cos` 1, `cosf` 4, `log10` 4, `pow` 3, `sin` 1
and `sinf` 4. The `sin` and `cos` family calls sit in the pickup-widget and
carousel UI, not in program generation. `log10` is the inverse converters plus
one UI call. The third `pow` is the global string-level converter, which writes
outside the 1,092-word program. Building a program from parameters does not
call the inverses.

## Factory image against firmware 2.23

**Static.** The comparison is the low 24 bits of the host render against
sectors 0–59 of `TylerVariax_2.23.vxf`. All 60 firmware programs pass the
additive checksum: the first 1,091 words sum modulo `2^24` to word 1091.
The host render matches none of the 60 programs. Raw agreement runs from 999
of 1,092 words (T-Model-4 and T-Model-2) to 1,087 (Acoustic-4 and Acoustic-2).
The 2,826 differing words have four causes, and none is unclassified.
Pickup-asset words, names, enables, string levels, alternate-tuning words,
body integers and the acoustic selector do not appear in the difference list.
The 12-string EQ overlay does not appear either: where the host writes words
686–751, firmware 2.23 already has those words.

| Cause | Differing words | What the host wrote | What firmware 2.23 stores |
| --- | ---: | --- | --- |
| Catalog version | 240 | asset bytes at words 767–770 | `0x64 0x32 0x31 0x31` (`d211`) on all 60 |
| Disabled pitch template | 1,004 | the bundle knobs, including when pitch FX is off | one constant curve on the 56 disabled presets |
| Checksum | 60 | the bundle SYST integer at word 1091 | the sum of the image's first 1,091 words |
| Stored body word | 1,522 | the body asset | a different stored word on 41 programs |

**Static.** The bundle SYST integer equals the host render's own sum on 0 of
60 programs, and it equals the firmware checksum on 0 of 60. `UpdatePatchStruct`
stores that integer. It does not recompute the sum. Firmware opcodes `0x43`
and `0x61` recompute it. The ASCII string `d211`, and the same four words as
contiguous little-endian `uint32`s, are absent from the Mac executable, the
Windows executable and `WB2Base.ast`. Body assets store `t199`, `v199`,
`x199`, `y199` or `z199` in those four words. The six pitch words of the
disabled template are absent as a contiguous sequence from all three files.
The twelve mix words, `scalar(0.7)` six times then `scalar(0.3)` six times,
occur once in `WB2Base.ast`, at words 752–763 of Acoustic G12. Acoustic-4
uses that body with pitch FX enabled, so the host overwrites those words
from the bundle. The disabled programs still store that mix sequence.

**Inferred.** Something other than Workbench HD 2.15's `UpdatePatchStruct`
normalized the factory image: it stamped `d211`, replaced the disabled pitch
block, and stored a real checksum. The host itself writes the bundle encodings
even when pitch FX is disabled, which is why skipping those parameters does
not shrink the gap.

**Static.** The disabled template, present whenever pitch FX is off, is:

| Words | Firmware value | Host formula |
| --- | --- | --- |
| 680 | `0xFF92C6` | `pitch(-0.04)` |
| 681 | `0xFFAE15` | one count above `pitch(-0.03)`, which is `0xFFAE14` |
| 682 | `0x7F40DA` | `pitch(11.93)` |
| 683–685 | `0x7F7777` | `pitch(11.95)` |
| 752–757 | `0x599999` | `scalar(0.7)` |
| 758–763 | `0x266666` | `scalar(0.3)` |

**Static.** Reso-5 in sectors 50 and 55 already matches that template at words
756 and 762, so those two programs contribute 16 template differences rather
than 18. The other 54 disabled programs differ at all 18 words. The four
enabled programs encode the bundle knobs with the formulas above and match
firmware at those words. Stamping `d211`, stamping this template on disabled
programs, and recomputing the checksum makes 19 of 60 programs exact. Those
substitutions are observed image differences. They are not steps of the 2.15
host writer.

The 19 programs that then match are JazzBox-5 (sectors 0 and 40), JazzBox-4,
Acoustic-5 (2 and 45), Acoustic-4, Acoustic-3, Acoustic-2, Acoustic-1,
Spank-5, Lester-5, Special-4, R-Billy-5, Chime-5, Semi-4, Reso-5 (50 and 55),
Reso-4 and Reso-1. All six acoustic programs are in this set.

**Static.** The other 41 programs still differ, and every one of them differs
at word 1010 and therefore at the recomputed checksum. Ten of the 41 differ
only there: Reso-2 (sectors 1 and 53), T-Model-5, Spank-3, Special-5,
R-Billy-4, Chime-4, Semi-5, Reso-3 and Open D. The remaining 31 also differ
in the body-asset region. Besides word 1010 there are 94 such indices, all
between words 5 and 147, with gaps. The committed factory JSON lists each
index, host source and cause. The word values are in the private report.
Words 5–22 differ on T-Model-4 and T-Model-2 only. Of the 1,522 stored-body
differences, 1,332 are 256 or more counts apart, 169 are one count, 18 are
2–15 counts, and 3 are 16–255 counts. At
word 1010 specifically, 21 of the 41 gaps are within 3 counts and the other
20 replace the mantissa. The same body id can go either way: Spank-5 matches
the Spank asset, while Spank-2 does not, with the same pickup models.
Searching the 24 body assets at the same word index, the only alternate that
matches another body is Chime-4 word 1010, which equals Chime FullCircle's
word 1010. The other 40 alternate sets are not a copy of another 2.15 body
at those positions. Of the 1,522 firmware values, 1,039 do not occur at any
word of any body asset. Every one of the 1,522 words is tagged `body-asset`
by the host writer. No 2.15 parameter writes words 5–147 or word 1010.

**Static.** The 1,522 firmware words are not a second copy of a Workbench HD
2.15 body. Every contiguous run of six or more differing words, packed as
3-byte little-endian program words, occurs in `TylerVariax_2.23.vxf` only at
that program's own sector. The same runs as 4-byte little-endian `uint32`s
are absent from `WB2Base.ast`, both Workbench HD executables, `wb2.imb`,
`FactoryPresets.bun`, and the GearBox 3.72 `GP2.ast`, `tw_app.ast` and
`gp_app.ast` files. One 5-word Lester-4 fragment collides inside
`WB2Base.ast`; the longer runs from that program do not. There is one
`WB2Base.ast` in the local 2.15 extract and no older Workbench HD catalog
beside it.

**Static.** The gaps are patterned, not a scrambled catalog. Where words 48,
50 and 52 differ, every one is the host word plus one count. Words 106, 110
and several neighbors are exactly one count below the host word on every
program that differs there. T-Model-4 and T-Model-2 share an 18-word run at
words 5–22 in which every word congruent to 0 mod 3 is the host word minus
`0x50505`, and every word congruent to 1 mod 3 is the host word minus
`0x18E5B`. At word 1010, 21 of the 41 gaps are −2, −1, +1, +2 or +3. The
larger word-1010 gaps come in sets two counts apart, so they are shared
alternate values plus a one-or-two-count stamp.

**Unverified.** No local asset file is the builder that wrote those words.
What would settle byte-for-byte factory parity is that builder's catalog, or
a program saved by Workbench HD 2.15. This pass does not invent a blend
between pickup enables and the body filter. These are stored flash bytes.
Whether the DSP reads the electric body-filter region at runtime remains the
firmware question in
[#473](https://github.com/guirossibrum/VariaxWorkbench/issues/473). Matching
bytes are not an audio identification.

**Unverified.** What the bundle's SYST integer was summed over is not known.
It is neither the host render's sum nor the firmware checksum.

## Five packed programs

**Static.** After sector 59 the type-1 image holds five more 3,276-byte
programs, packed rather than sector-aligned. Each passes the same checksum.
None is a render of `FactoryPresets.bun`. Each has body firmware code 0 and
version bytes `n182`. The nearest 2.15 body, by Hamming distance over all
1,092 low-24-bit words, is still hundreds of words away:

| Packed index | Name | Nearest 2.15 body | Words different |
| ---: | --- | --- | ---: |
| 0 | 89-NECK | Special Bird | 628 |
| 1 | 89-NECK TAP | Special Bird | 618 |
| 2 | 89-BRDG/NECK | Lester Flametop | 557 |
| 3 | 89-BRIDGE TAP | Lester Flametop | 562 |
| 4 | 89-Bridge | Lester Flametop | 552 |

**Unverified.** How firmware selects these five programs at runtime is the
open point already recorded in the dispatch audit. Their pitch words are the
asset-style pattern, not the disabled-pitch template.

## Rust offline renderer

[#523](https://github.com/guirossibrum/VariaxWorkbench/issues/523) implements the
host writer in `src/families/workbench_hd/program.rs`. It takes the #520 WB2P
reader's complete, named preset, caller-supplied decoded model payloads keyed
by MINFO ID, and the 60 default EQ coefficient words. It selects the EQ overlay
from the copied body before writing the preset's pitch flag. It has no guitar
model input. Gain and volume use the pinned Rust `libm` pow under every build
profile. The assets and EQ coefficient inputs used for verification stay local.

On Linux the Rust output matches the #504 Python oracle for all 65,520 words
across 60 factory presets, including all four bodies that retain their own EQ.
A separate comparison matched 502 gain and volume words from the original
Mac converters under CPU emulation. macOS and Windows Rust runs of this
comparison remain pending.

**Unverified.** Byte-exact agreement with a guitar remains unverified. What
would settle it is an owner-run read of a stored program, which this pass
does not request and did not perform. The 300/600 result in
[factory program parity](factory-program-parity.md) does not transfer: there
the host computed every coefficient and still missed the archive, while here
the host copies tables and the archive matches that copy except for the image
differences above.

## Reproduction

The script refuses a file whose SHA-256 is not one of these:

| File | SHA-256 |
| --- | --- |
| `TylerVariax_2.23.vxf` | `2fef487fa9e16ff0db123d8c7a53ffc8bfdcdf0cf7e100d20f91f305f10f01cf` |
| `FactoryPresets.bun` | `aa39230491ceee7f49db8b1b7aca0d721ab6654d2b433b4e512b81d76fa48d1f` |
| `WB2Base.ast` | `80286d1101f879affe3ebacc629d229e9690d9f0febd829778ca5a9baab9cfd3` |
| Workbench HD Mach-O | `531bbcf1a187afe4243c9e48af491acb64841f3986383bb099c69fd9a0be1fe8` |
| Workbench HD.exe | `be268d1a7e22ce792e9055152a81bb013edd8047fb87c2236dd4bce057f8a3cd` |
| `default12StringEQCoeffs` | `e5c99aa2410b6deaf959689d1344fc9a3e9b4a3ebff1c15bd2685f6d7e1c8baa` |

From the issue worktree, with the project interpreter that provides Unicorn
2.1.4:

```sh
PYTHONPATH=scripts /path/to/.tools/python/bin/python scripts/map_jtv_program_math.py \
  /path/to/TylerVariax_2.23.vxf \
  /path/to/FactoryPresets.bun \
  /path/to/WB2Base.ast \
  "/path/to/Workbench HD" \
  --windows-exe "/path/to/Workbench HD.exe" \
  --apple-libm /path/to/libsystem_m_x86_64_text.bin \
  --private-dir /path/to/analysis/reports/504-jtv-math \
  --check-dir research
```

`--check-dir` rebuilds the three JSON documents and requires exact text.
`--apple-libm` must be the pinned `libsystem_m` text above. The private
directory receives `jtv-math-factory-words.json`, the 2,826 host and firmware
words. That file is not committed. Each program in the committed factory
document carries one SHA-256 over its differing firmware words in ascending
index, three little-endian bytes each. A program with no differences hashes
the empty input.
[research/jtv-math-factory.json](../../research/jtv-math-factory.json) lists every
differing word with its host source and cause, and not the word values.
[research/jtv-math-conversions.json](../../research/jtv-math-conversions.json)
records the emulation. The documents contain names, indices and hashes. They
do not contain raw program or model payloads.
