# POD X3 parameter table

This page is the #508 catalogue for both tones of POD X3, POD X3 Live, and
POD X3 Pro. It records wire position, the ranges that are actually printed or
stored, the display conversions that were isolated, and where a value changes
with the model. It does not name every knob. A slot whose factory tones carry
a tag and a float is a parameter position. Which on-screen control that slot
is remains unverified unless a sentence below says otherwise.

The machine-readable census is
[research/pod-x3-parameters.json](../../research/pod-x3-parameters.json).
Iteration 2's executed display math is
[research/pod-x3-display.json](../../research/pod-x3-display.json).
Iteration 3's owned-x87 pow rerun is
[research/pod-x3-x87.json](../../research/pod-x3-x87.json).
Model ids and printed MIDI Values stay in
[research/x3-model-crosswalk.json](../../research/x3-model-crosswalk.json) and
[research/x3-models.json](../../research/x3-models.json). Those #502 files are
cited and not rewritten here. Firmware container, banks, and GearBox transport
are [docs/research/firmware-x3-dispatch.md](../research/firmware-x3-dispatch.md).

Labels used below: **static** is a byte, hash, instruction, or manual sentence.
**Inferred** is a grouping. **Emulated** is a result from executing original
instructions in a CPU sandbox. **Native** is one real x87 instruction from
the owned helper on this CPU. **Unverified** is a runtime, name, or formula
this pass did not settle.

## Sources

| Source | Pin | Role |
| --- | --- | --- |
| `tngbean.x3f` | SHA-256 `9b7dcb2c2561a36125a226d5c934ccbfe49c746dd982e0f38cc677427ac1d6c6`, version word `0x02000000`, product `0x000C0000` | POD X3 firmware archive. **Static.** |
| `tnglive.x3f` | SHA-256 `b884ec51b17adb9fa9eaa17cf54dc586daff788f7a8a6ecfa171607e0f12a2d4`, version word `0x02010000`, product `0x000C0001` | POD X3 Live firmware archive. **Static.** |
| POD X3 Pro firmware | not in the local set | Product `0x000C0002` is the editor map only. **Unverified** as an image. |
| GearBox.exe 3.72 | SHA-256 `e643d4c497dd7030b55649b644550a4394ff78440bc06cef4513e3731f297d7d`, PE32, image base `0x400000` | Windows display math. The CRT is statically linked. The import table has no `MSVCRT`. **Static.** |
| Apple libSystem.B.dylib 88.3.9 i386 | SHA-256 `36f2a3fbaa04d2ddc7a7ad600c083c637ff28fcae5aa86252509742b16325358`, 1,886,600 bytes | The libm slice named by the Mac GearBox link command. **Static** identity. |
| Advanced Guide Rev E, Model Gallery Rev B, MIDI CC Reference Rev F | SHA-256 `6c0678e8549c64f269a04b810d7e3eb9760344e3757df1645eb7dd1cab9d2656`, `9eeb02ba86cc7c778536c5aa7ea847753c6dd3afc821a09693db09a40ef0f7bb`, `5951daf6229902c3c2994c3f8833a197e3b7a82b79c8c961d3abd036175a4e84` | Printed controls and CC numbers. **Static** as document text. |
| PODxt Live 3.01 table | [research/podxt-live-parameters.json](../../research/podxt-live-parameters.json) | Comparison only. Its offsets are not X3 offsets. |

`scripts/verify_pod_x3_parameters.py` walks both archives with
`scripts/map_x3_banks.py`, skips duplicate bank `0x2`, and checks the JSON.
The block word-sum check inside that walk is the same Python recount already
recorded by #502. It is not an ARM execution of the firmware checksum.

The three `l6podx3` driver directories are USB audio drivers. #502 records
the ASIO name strings. They are not this parameter table.

## Two tones

A preset is two consecutive 0x800-byte tones, 0x1000 bytes. **Static** in the
#502 bank walk and in this recount. The unique banks hold 756 tones, which is
378 pairs. Bean and live words match on all 756 tones
(`bean_live_word_mismatches` is 0). **Static.** Bank `0x2` is the duplicate
copy described by #502 and is not counted twice.

Both tones are full records. The name `This Is Tone 2` occurs once. **Static.**
405 of the 512 words are equal across a pair on at least 95 percent of the
378 pairs. **Static** as a count. That does not mean Tone 2 is a shared
default blob.

GearBox stores one 0x800 blob at host index 0 and one at host index 1
(`docs/research/firmware-x3-dispatch.md`, GearBox 3.72). **Static** in that decompile.
USB bytes after the `0x90000` vtable call remain **unverified** there.

MIDI is a second wire, not the tone layout. POD X3 Live and POD X3 Pro share
one CC number space. Advanced Guide Rev E, System page 2, says the MIDI
channel chosen on the display is Tone 1 and Tone 2 uses the next channel.
Transmit stays on channel 1 when Omni is selected. **Static** document text.
Whether channel 16 wraps to 1 is **unverified**. Hardware CC 66 is an
additional Tone 1 or 2 toggle, minimum 0, maximum 127, TX and RX, on the
Live/Pro column of MIDI CC Reference Rev F. How CC 66 and the next-channel
rule interact is **unverified**. The desktop POD X3 column is absent from
that Live/Pro CC cell. GearBox's software table uses CC 66 as Amp Model Bank
Select 0–2, not as a tone toggle. **Static** document text. Do not copy one
table onto the other.

## Firmware tone record

Each tone is 2048 bytes. Fields below are big-endian 32-bit words. The name
occupies bytes 0–15, four bytes reversed inside each word. **Static**,
confirming #502. The census of all 512 words, including every constant, is
the `words` array in the JSON.

| Word | Byte | What the 756 tones do | Label |
| ---: | ---: | --- | --- |
| 0–3 | 0 | Name. Top word 0 is `User` reversed, 118 tones. | **Static** layout. |
| 4 | 16 | 0 on 753 tones. The other values are `0x00007900` (2) and `0x00007300` (1). | **Unverified.** |
| 5–8 | 20 | Constant 0. | **Static.** |
| 9 | 36 | `0x000C0000` on 537 tones, 0 on 219. | **Static** values. The family id is **inferred**. Why 219 tones are 0 is **unverified**. Bean and live still match, so this is not a per-image product stamp. |
| 10–12 | 40 | High-unique, top 0. | **Unverified.** |
| 13 | 52 | Five values. `0x00020000` (No Amp) on 508 tones, 0 on 153, then `0x00027f00` (90), `0x00020200` (4), `0x00027f1c` (1). | The No Amp hits are **static**. The word is not a clean model selector. The other three values are **unverified**. |
| 14 | 56 | 84 values. Top `0x42F00000` is the float 120, on 444 tones. | 120 is **static**. Reading the field as tempo BPM is **inferred**. |
| 15 | 60 | 27 values, top 0. | **Unverified.** |
| 16–17 | 64 | Tag `0x3F100000` on every tone. Value word has 107 values, top float about 0.496063 (63/127) on 174 tones. | Tag and value are **static**. The knob name is **unverified**. |
| 18–19 | 72 | Constant 0. | **Static.** |
| 57 | 228 | Amp or preamp model id. 98 values, all 756 are catalog ids. Top `0x0002001A`, 1965 Plexi 45, 136 tones. | Id match is **static**. Calling this the amp/preamp field is **inferred** from kind and from the tag block that follows. |
| 58 | 232 | Constant `0x00030000`. | **Static** value. Meaning **unverified**. |
| 59 | 236 | Five values, top `0x06000001` on 609 tones. None is a catalog model id. | **Unverified.** Cabinet or enable remains a guess. |
| 60–71 | 240 | Six tag/value pairs. See the amp block below. | Positions **static**. Knob names **unverified**. |
| 127 | 508 | Stomp model. 29 values, all 756 catalog ids. Top Classic Distortion, 170 tones. | Same label split as word 57. |
| 128 | 512 | Constant `0x00020003`. That number is also the catalog id of Line 6 Twang. | **Static** constant. It is not a model selector. A constant that equals one catalog id is a collision, not a choice. |
| 162 | 648 | Mod model. 22 values, all 756 catalog ids. Top Sine Chorus, 281 tones. | Same label split as word 57. |
| 163 | 652 | `0x00050003` on 497 tones, `0x00020004` (Line 6 Bayou) on 259. | **Unverified.** The Bayou id is a collision risk, not a demonstrated selector. |
| 197 | 788 | Delay model. 14 values, all 756 catalog ids. Top Tube Echo, 193 tones. | Same label split as word 57. |
| 198 | 792 | `0x00050004` on 532, `0x00020005` (Line 6 JTS-45) on 224. | **Unverified**, same collision caution. |
| 201 | 804 | High-unique float whose preceding word is constant. | Position **static**. Name **unverified**. |
| 202–209 | 808 | Four delay tag/value pairs. | Positions **static**. Names **unverified**. |
| 232 | 928 | Reverb model. 14 values. 626 are catalog ids, top Standard Spring, 180 tones. The other 130 tones are all `0x02040002`. | The split is **static**. `0x02040002` has no row in `x3-models.json`. PODxt Live names that same number Lux Spring. That is a PODxt string, not an X3 name. The X3 name is **unverified**. |
| 233 | 932 | `0x00050005` on 736, `0x00020006` (Line 6 Class A) on 20. | **Unverified**, same collision caution. |
| 235–242 | 940 | Four reverb tag/value pairs. | Positions **static**. Names **unverified**. |
| 269 | 1076 | `0x02000000` on 441, `0x02000001` on 315. | **Unverified.** The high half matches the Dynamics family prefix and is not a full model id. |
| 271 | 1084 | 59 floats, top 0.04 on 191 tones. Preceded by constant `0x3F000003`. | **Static** values. Name **unverified**. |
| 273 | 1092 | 84 floats, top -58.0 on 178 tones. | **Static** as a stored decibel-shaped float. The Advanced Guide's loop example also shows -58 dB, and loop send is printed as -80 to 0 dB. Assigning this word to loop send is **inferred** and **unverified**. Bean tones have no loop jack and still carry the word. |
| 304–308 | 1216 | A small float region with constant tags `0x3F100001` and `0x3F100000` around words 306 and 308. | **Unverified** names. |
| 339–355 | 1356 | Word 339 is `0x08000000` or `0x08000001`. Eight unit-float values follow at words 341, 343, 345, 347, 349, 351, 353, and 355, with constant tag words between them. Several tops sit within 1e-7 of n/127. | Positions **static**. Calling the eight values the EQ bands is **inferred** from the guide's four frequency/gain pairs and is **unverified**. |
| 372 | 1488 | Wah model. 6 values, all 756 catalog ids. Top Vetta Wah, 720 tones. The MIDI table prints 8 wah models. | Id match **static**. Factory tones do not use every printed wah. |
| 373 | 1492 | Constant `0x00020002`, which is also Line 6 Sparkle. | **Static** constant, not a selector. |
| 375–376 | 1500 | Tag `0x3F000001` on every tone. Value top is about 0.496063 on 298 tones, 19 values. | Position **static**. Wah position is **inferred** and **unverified**. |
| 408 | 1632 | `0x00050002` on 541, `0x00020001` (Line 6 Clean) on 215. | **Unverified**, same collision caution. |
| 443 | 1772 | `0x00050009` on 540, `0x0002000C` (Line 6 Insane) on 216. | **Unverified**, same collision caution. |

Words 460–511 are in the JSON. Little-endian unaligned hits that overlap these
big-endian ids are not separate parameters.

A modal float within 1e-7 of n/127 is recorded in the JSON `top_float`. Exact
0.0, 0.5, and 1.0 also occur. **Static** for those tops. A claim that every
stored knob is a 7-bit step is **unverified**. PODxt stores the 7-bit step
itself. X3 stores a float.

## Blocks and model-dependent tags

The tag's low 16 bits are a slot index. The same index appears in different
file order for different models. Family `0x3F10` is the unit-float family in
GearBox `FUN_00456d50`. Family `0x3F01` is the family that takes the
`20 * log10` path in that function. **Static** as tags seen in the tones and
as the switch in the decompile. The decompile is not original source.

Factory occupancy is not the editor's full knob list. A tag absent from a
model's factory tones may still exist in GearBox.

Amp and preamp, model word 57. Six tag groups:

| Tones | Models | Tags in file order |
| ---: | --- | --- |
| 555 | 71 amps, including 1965 Plexi 45 | `4, 2, 1, 0, 3, 5` |
| 58 | 21 amps, including 1974 Rock Classic, 1968 Flip Top, Line 6 Sub Dub, Line 6 Tube Preamp | `4, 1, 0, 3, 5, 2` |
| 85 | Preamp Modern (62), Console (23) | `3, 6, 0, 11, 1, 2` |
| 32 | Preamp American Classic (24), Vintage (8) | `6, 2, 8, 7, 9, 1` |
| 20 | Preamp Vintage UK | `9, 8, 7, 6, 3, 11` |
| 6 | Preamp Lo-Fi | `8, 9, 10, 7, 6, 3` |

The Advanced Guide, chapter 5, prints six guitar tone knobs (Bass, Mid,
Treble, Pres, Drive, Vol) and six bass knobs (Bass, Lo Mid, Hi Mid, Treble,
Drive, Vol). Preamp controls are a longer list of level and frequency pairs.
The guide says the controls are individually crafted per amp. **Static**
document text. Which tag index is Drive, and the per-model curve, are
**unverified**. The two amp signatures and four preamp signatures are
**static** occupancy.

Stomp word 127 has 15 tag signatures across Distortion, Dynamics, and Filter.
Mod word 162 has 11. Delay word 197 has 5. Reverb word 232 has 2. Wah has one
tag, `0x3F000001`, on all 756 tones. The model lists are `blocks.*.tag_groups`
in the JSON. **Static** occupancy. Knob names **unverified**.

Chapter 5's stomp knobs vary by family (Drive/Gain, Tone, Contr, Mid, Treble,
Bass, Blend, Mid Fq, Sust, Level, Sens, and the filter list). That is why a
stomp signature often ends in zero tags. **Inferred** from the guide plus the
zero tags. The pairing of a printed name to a tag index is **unverified**.

## Display conversions

Isolated and executed:

GearBox `FUN_004bae30` (`0x4BAE30`–`0x4BAE5B`) returns -100 when the float
argument is 0, and otherwise `20 * log2(x) * 0.3010299956639812`. The body
contains the x87 instruction `FYL2X` (`D9 F1`). **Static** decompile and
bytes. Mac GearBox calls `_log10` and multiplies by 20 in the corresponding
display sites, including `FUN_000043e6`, which uses -120 at the ±0.999 ends.
**Static** decompile. The Mac function was not executed as a whole because it
writes through caller pointers. The transcendental call was.

The harness maps GearBox.exe and the pinned 88.3.9 slice into private Unicorn
memory. It does not start either process. Import calls trap. The Apple
`20 * log10` column is `_log10` followed by one harness `FMUL` by the exact
double 20. That multiply is not an Apple library instruction. GearBox's own
multiply is inside `FUN_004bae30`.

Unicorn's i386 helpers implement `FYL2X` with host double conversions. Guest
control flow does not authenticate a physical historical x87 unit. The same
limit is stated in `docs/research/apple-tiger-math.md`. These results are **emulated**
under that limit.

| Input float32 | Windows `FUN_004bae30` | Apple `_log10` times 20 | Bytes |
| --- | --- | --- | --- |
| 0 | `-100` exactly (`00000000000059c0`) | not called | Windows special case. **Emulated.** |
| 0.001 | `0f0a8afcffff4dc0` (about -60) | same | match |
| 0.01 | `38eca001000044c0` (about -40) | `36eca001000044c0` | differ by 2 ULPs |
| 0.1 | `631ad4fdffff33c0` (about -20) | same | match |
| 0.5 | `7f58c724181518c0` (about -6.0206) | same | match |
| 1 | `0` | `0` | match |
| 120/127 | `2884f8e24984dfbf` (about -0.49245) | same | match |

`_ldexp` at GearBox `0x57FE90` is the Visual Studio 2003 CRT identified by
Ghidra's signature match, which is not a Microsoft attestation. Its normal
path calls `__ctrlfp`, `__decomp`, and `__set_exp`. `__ctrlfp` returns the
x87 control word and does not call the OS. Six finite calls matched Apple
`_ldexp` byte for byte. **Emulated.**

| x | exp | Both results |
| --- | ---: | --- |
| 1 | 1 | `0000000000000040` (2) |
| 1 | -1 | `000000000000e03f` (0.5) |
| 0.5 | 10 | `0000000000008040` (512) |
| 1.5 | 0 | `000000000000f83f` (1.5) |
| 3 | -2 | `000000000000e83f` (0.75) |
| 0 | 5 | `0000000000000000` (0) |

GearBox calls pow through `FUN_00580ba0` at `0x580BA0`. Twenty-six `E8`
sites target that dispatcher. The only `E8` to `FUN_00580bfd` is the
dispatcher's own call at `0x580BEB`. **Static** in the pinned exe. The
dispatcher reads `DAT_006ab9c0`. That dword sits in BSS, and the mapped
image holds 0, so the x87 path runs. The SSE2 stub at `0x588C20` stays
unentered. **Emulated.** The x87 path stores the base and the exponent as
stack doubles, puts the exponent's high dword in `EAX`, and calls
`FUN_00580bfd` (`0x580BFD`). That body compares the x87 control word with
the immediate `0x027F`. The harness sets `FPCW` to `0x027F` and `MXCSR` to
`0x1F80` before each call, and the body is entered. **Static** prologue,
**emulated** calls.

Each result is compared byte for byte with Apple libSystem 88.3.9 `_pow`
and with Rust `libm` 0.2.16 `pow` from the pinned soft-float helper
(archive SHA-256
`b6d2cec3eae94f9f509c767b45932f1ada8350c4bdb85af2fcab4a3c14807981`).
Primary Apple rows use control word `0x037F`. The comparison is those two
libraries. Unicorn's i386 helpers still implement `FYL2X`, `F2XM1`, and
`FSCALE` with host conversions. **Emulated** under that limit.

Five identity pairs plus the 256 display pairs below are 261 rows. Windows
matches Apple on 176 and Rust on 176. Apple matches Rust on 259. The other
two are `pow(10, -3)` and `pow(10, -2)`, where all three byte strings
differ. Windows versus Apple is 0 ULP on 176 rows, 1 on 57, 2 on 13, 3 on
10, 4 on 3, 7 on 1, and 9 on 1. The 9 ULP row is knob 7 of 127 with
exponent 2: Windows `3a8bba1729e3683f`, Apple and Rust
`438bba1729e3683f`. The 85 unequal rows were repeated with Windows `FPCW`
`0x037F` and with Apple at `0x027F`. All 85 Windows results are the same
bytes at both control words, the body is entered both times, and neither
Apple control word matches those Windows bytes.

| Call | Windows `FUN_00580bfd` | Apple `_pow` | Rust libm 0.2.16 |
| --- | --- | --- | --- |
| `pow(2, 3)` | `0000000000002040` (8) | same | same |
| `pow(4, 2)` | `0000000000003040` (16) | same | same |
| `pow(10, -3)` | `f6a9f1d24d62503f` | `fda9f1d24d62503f` | `fca9f1d24d62503f` |
| `pow(10, -2)` | `7914ae47e17a843f` | `7c14ae47e17a843f` | `7b14ae47e17a843f` |
| `pow(9, 0.5)` | `0100000000000840` | `0000000000000840` (3) | same as Apple |

That Windows column is the iteration-2 Unicorn result. Unicorn's helpers for
`FYL2X`, `F2XM1`, and `FSCALE` convert through host doubles.

Iteration 3 runs the same body and replaces each of those three instructions,
plus `FRNDINT`, with one instruction from
`scripts/x87_instruction_reference.c` through
`scripts/native_x87_reference.py`. The last narrowing is that helper's
`FSTPL`. GearBox stays inside Unicorn. The helper saves and restores the host
x87 state, uses the live control word, and links no libc. **Native** on this
CPU for those instructions. **Emulated** for the surrounding guest
instructions. The self-check `FYL2X` of 2 and 3 is tbyte
`d043ebfd1c0de0ca0040` at both `0x027F` and `0x037F`. The helper library
SHA-256 is
`03eb297a481a5f64a5100dafc4c44906e39bdfa6eb76d841bf9fe38f0df366ec`,
built by gcc 16.2.1. This is one current CPU, not every historical Intel CPU.

All 261 calls enter the x87 body and leave the SSE2 stub unentered. Every
substituted instruction sees `FPCW` `0x027F`. Two hundred fifty-nine rows
execute `FYL2X`, `FRNDINT`, `F2XM1`, and `FSCALE` once each. Knob 0 with
exponent 0.5 executes `FRNDINT` once. Knob 0 with exponent 2 executes
`FRNDINT` twice. The helper's `FSTPL` matches Unicorn's `FSTP` qword of that
same 80-bit value on all 261 rows, so the store rounding is not where the
libraries differ.

Seventy-seven of the 85 Unicorn-versus-Apple gaps close. Eight survive, each
at 1 ULP. Two display rows whose Unicorn Windows double matched Apple now
differ by 1 ULP. Native matches Apple on 251 rows and Rust on 253.
`pow(9, 0.5)` and knob 7 with exponent 2, the old 9 ULP row, now match Apple
and Rust. `pow(10, -3)` and `pow(10, -2)` now match Rust and sit 1 ULP from
Apple.

| Row | Native `FSTPL` | Apple | Rust libm 0.2.16 | Old Unicorn double |
| --- | --- | --- | --- | --- |
| `pow(10, -3)` | `fca9f1d24d62503f` | `fda9f1d24d62503f` (1 ULP) | same as native | `f6a9f1d24d62503f` |
| `pow(10, -2)` | `7b14ae47e17a843f` | `7c14ae47e17a843f` (1 ULP) | same as native | `7914ae47e17a843f` |
| knob 17, exponent 0.5 | `20ecce295b6ad73f` | `1fecce295b6ad73f` | same as Apple | opened; the old bytes matched Apple |
| knob 49, exponent 0.5 | `9880ef0875e0e33f` | `9780ef0875e0e33f` | same as Apple | opened; the old bytes matched Apple |
| knob 58, exponent 0.5 | `cc67239313a0e53f` | `cb67239313a0e53f` | same as Apple | same bytes |
| knob 68, exponent 0.5 | `20ecce295b6ae73f` | `1fecce295b6ae73f` | same as Apple | same bytes |
| knob 9, exponent 2 | `c153638ef591743f` | `c253638ef591743f` | same as Apple | `bf53638ef591743f` (2 ULP from native) |
| knob 18, exponent 2 | `c153638ef591943f` | `c253638ef591943f` | same as Apple | `bf53638ef591943f` (2 ULP from native) |
| knob 36, exponent 2 | `c153638ef591b43f` | `c253638ef591b43f` | same as Apple | same bytes |
| knob 72, exponent 2 | `c153638ef591d43f` | `c253638ef591d43f` | same as Apple | same bytes |

Those eight display rows are the knob positions whose doubles still differ.
`FUN_00474c10` keeps bits `0x1000fff` of the format word, so laws `0x1000002`
and `0x1000003` still call pow and return `pow * (hi - lo) + lo`. **Static.**
All 35 direct callers narrow that float10 before later use. Fourteen use
`fstp dword`. Twenty-one use `fld st(0)` and `FUN_0057e318`, the CRT
real-to-int helper. **Static** next-instruction bytes. The text printer
`FUN_00473990` masks the same word with `0x103f000` when bit `0x1000000` is
set, which drops the law bits. Laws 2 and 3 therefore arrive as selector
`0x1000000`. That arm calls `FUN_00422880`, which formats its float with the
string `%f` at `0x5A7A7C`. **Static.** `%f` has no precision field. The C
default for that conversion is 6 digits after the decimal. The printer does
not call pow and does not call `FUN_00474c10`. Other printer arms use `%.0f`
(`0x5C1BFC`), `%.1f` (`0x5C1C04`), `%.2f` (`0x5B0110`), and `%.3f`
(`0x5C1BF4`) through `FUN_00421c10`. **Static** strings. `FUN_00421c10` was
not executed.

For the 256 display rows, `y = pow * (22000 - 10) + 10` was narrowed in this
process. The endpoints are the image doubles at `0x5C1990` and `0x5C4510`
and the iteration-2 harness constants. They are not a measured min and max
for every control. Float32 of the pow, float32 of `y`, truncation of `y`,
half-up integer of `y`, and host `%.0f`, `%.1f`, `%.2f`, `%.3f`, and `%.6f`
of `y` agree for the native Windows body, Apple, and Rust on all 256 knobs.
The number of knob positions whose displayed text or stored byte differs is
0. GearBox's own sprintf was not executed. No classified caller writes the
pow double into the 0x800 tone. The tone stores from `FUN_00456d50` do not
call pow.

Apple `_log(2)` is `ef39fafe422ee63f` and Apple `_floor(1.5)` is
`000000000000f03f`. **Emulated** Apple, from iteration 1. Windows log and
floor remain **unverified**.

`FUN_00474c10` (`0x474C10`) is thiscall. `ECX` is the object, the float
knob is the stack argument, and the callee pops that argument. The harness
stubs integer endpoints 0 and 127, and the methods at `vtable+0x48` and
`vtable+0x50` return the doubles 10 and 22000. Those doubles are harness
constants written into the stubs. Twenty-one format codes from the switch
each ran for knobs 0 through 127. No format faulted. **Emulated.**

Formats `0x1000002` and `0x1000003` are the ones that call `FUN_00580ba0`.
The captured stack pair is `knob/127` with exponent 0.5 or 2. The exponents
are the image doubles at `0x5B0808` and `0x5B0108`. **Static** constants,
**emulated** calls, 128 times each. Both formats return 10 at knob 0
(`0000000000002440`) and 22000 at knob 127 (`00000000007cd540`). Knob 1
and knob 64:

| Format | Knob 1 | Knob 64 |
| --- | --- | --- |
| `0x1000002` (exponent 0.5) | `fe83621730a59e40` (about 1961.30) | `ff8362173082ce40` (about 15620.38) |
| `0x1000003` (exponent 2) | `21c7fe4c0dba2640` (about 11.36) | `0b39f6676adab540` (about 5594.42) |

The other exercised formats also finish all 128 knobs. Format 5 returns
-120 at knob 0 (`0000000000005ec0`) and 24 at knob 127
(`0000000000003840`). Formats `0x1000015` through `0x1000018` store 0 for
every knob. Those cases call `FUN_00473300`, and this stubbed object
supplies no editor string for that lookup. Format `0x1000019` returns 0.5
at knob 0 and 1 at knob 127. Which on-screen control uses which format
remains **unverified**.

`FUN_0047b9f0` (`0x47B9F0`) is the 10 Hz–22 kHz map. It has no direct `E8`
caller. **Static.** It is virtual slot `+0x154` of the table at `0x5C43A0`.
**Static** dword. The two `call [edx+0x154]` sites are `0x47B99F`, inside
`FUN_0047b920`, and `0x5078D1`, in a switch of virtual forwards. **Static.**
`FUN_0047b510` stores that table into the object. Its one `E8` caller is
`0x476C49`, inside factory `FUN_004765d0`, case `0x2000014`, after
`operator_new(0x1ec)`. **Static** decompile. Case `0x2000015` constructs a
different class, `FUN_0047c190`, size `0x220`. The on-screen name of type
`0x2000014` was not recovered. The image doubles at `0x5C1990` and
`0x5C4510` are 10 and 22000. **Static.** With rectangle `{0, 0, 127, 100}`
and `vtable+0xec` returning 0, the iteration-2 run stored 128 float32 values
and a point count of 128. Index 0 is `00002041` (10), index 1 is `effe2941`
(about 10.625), index 64 is `4cbcf143` (about 483.47), and index 127 is
`00e0ab46` (22000). **Emulated** under Unicorn's x87 helpers. Those hertz
values were not re-run with the owned helper.

`FUN_00456d50` walks parameter records. The object pointer is a cdecl stack
argument. Four `fs:` accesses are replaced inside emulator RAM so the
function can run; the file on disk is unchanged. The query, classify,
allocator, record fill, and tag store are stubs. The rewrite arithmetic is
the original code. Family `0x3F30` is loaded with `fild` (`0x456FAA`) and
multiplied by the float32 at `0x5B0830` (`fmul dword` at `0x456FB6`). That
float is about 0.0078740157. Family `0x3F00` is loaded as a float. Both list
setups now return to the caller. **Emulated** control flow. Address 0 stands
in for the thread block because this Unicorn build ignores `FS_BASE`. The
parameter map gets an empty sentinel, parent pointer to itself and isnil at
byte `+0x31`, so the lookup returns not-found and the second half still
runs. `operator delete` at `0x57EA1D` is a one-byte return in emulator RAM
so the epilogue can finish. The file on disk is unchanged. The five x87
sites in that second half, `0x45726F`, `0x457392`, `0x4573A0`, `0x4573A6`,
and `0x4573AC`, use the same owned helper. **Native** on this CPU for those
instructions.

The empty list (`DAT_006a23cc` is 0, so id `0x02020000` is rewritten to
`0x02020007`) returns. It executes `FYL2X` twice, `FRNDINT` once, `F2XM1`
once, and `FSCALE` once, and stores ten tags. The first eight records match
the iteration-2 table below. The ninth store is tag `0x3F100001` and twelve
zero bytes. The tenth is tag `0x3F010001` and record
`000000000000003f00000000`, whose float32 at offset 4 is 0.5. A list node
whose id word is `0x02020000` skips that second half: no native x87
instruction, eight stores, and the same records as iteration 2. The
interpolation coefficients inside `FUN_004e85a0` were not recovered as named
formulas beyond these stores.

Empty list, stored tag and float. Aux is 1 on the integer rows and 0 on
the float rows.

| Input | Tag | Float |
| --- | --- | --- |
| `0x3F300020`, integer 0 | `0x3F100001` | 0 |
| `0x3F300020`, integer 127 | `0x3F100001` | 1 |
| `0x3F300022`, integer 64 | `0x3F010001` | 0.5039370059967041 |
| `0x3F303E1E`, integer 10 | `0x3F100000` | 0 |
| `0x3F303E1E`, integer 20000 | `0x3F100000` | 0.9611499309539795 |
| `0x3F000000`, float 0.05 | `0x3F100000` | 0.015151516534388065 |
| `0x3F000003`, float 1 | `0x3F010001` | 1 |
| `0x3F000004`, float 1 | `0x3F100001` | 1 |

The list that keeps `0x02020000` stores `0x3F000004`, `0x3F000004`,
`0x3F000003`, `0x3F000000` (0.0019230768084526062 for integer 10), and
`0x3F000000` (3.846153736114502 for integer 20000) for the five integer
records. Integer 20000 stays unhalved on that path. The three float-input
stores match the empty-list rows.

`FUN_005191a0` clamps to -120 dB outside ±0.999 and otherwise adds
`20 * log10(1 - abs(x))`. **Static** decompile. It stays unrun because of
the output pointers. Gate, decay, and the EQ endpoint sentences are on the
control-matrix page, with the curves this pass executed.

CPython, Linux libm, Wine, and the Variax coefficient CRT were not used as
this comparison.

## Comparison with PODxt Live 3.01

PODxt Live firmware 3.01, product `0x0003000A`, stores a 160-byte tone.
Controller `n` is payload byte `32 + n`. Encodings include `float7-nearest`,
`float14-nearest`, `float14-truncate`, `gate-db`, and `tempo-tenths`. The
table has 105 rows. **Static** in `docs/reference/podxt-live-parameter-table.md`.

X3 does not use that layout. A tone is 2048 bytes. A preset is two of them.
Parameters inside the tone are big-endian model ids and tag/float pairs.
MIDI CC numbers are the Live/Pro and GearBox controller wire. They are not
byte offsets in the 0x800 record. PODxt has no Dual Tone pair. X3's two
tones share one CC space and are distinguished by CC 66 and by the next MIDI
channel, as the manuals state.

Model ids overlap the PODxt catalog where `x3-model-crosswalk.json` has a
`podxt_id`. That file has 218 rows: Amp 107, Preamp 6, Distortion 10,
Dynamics 8, Filter 18, Mod 32, Delay 15, Reverb 14, Wah 8. MIDI Value present
on 206. Gallery heading absent on 2 (No Amp, V Tron). PODxt id present on 60.
Those counts are recomputed from the #502 crosswalk. **Static** as that file.

## Rust encoder

No POD X3 tone encoder is in this tree. `src/rig/hd500x_audio.rs` uses
`InternalEngineBehavior::PodX3` as the name of an offline audio-plan branch.
It does not read or write an 0x800 tone. The byte-for-byte comparison of
GearBox-encoded patches with a Rust encoder has no encoder to run.
**.l6t** factory files are `FORM`/`L6PA` containers. All 558 files under
the GearBox 3.72 Factory Preset folder have that form. The top level is
`PINF`, `LIST:PATC`, and `LIST:UNFO` (558 of each). `LIST:PATC` holds
`LIST:MODL` (7252). Each model holds one 12-byte `MINF` and its `PARM`
chunks (39599 `PARM`, every one 12 bytes). `LIST:UNFO` children are `IDAT`
558, `IAMP` 558, `IAPP` 556, `IAPV` 556, `ISTL` 222, `ISST` 124, `IAUT` 471,
`IPUS` 475, `IPUP` 476, `IINS` 32, `IBND` 52, `IGTR` 48, `ISNG` 32, and
`ICMT` 41. **Static** counts from a nested IFF walk. One file is 1992 bytes,
form size 1984, with per-model `PARM` counts 23, 2, 2, 1, 3, 9, 1, 1, 8, 2,
6, 6, 4.

The first `PARM` dword's big-endian high half is family `0x3F10` on 20572,
`0x3F20` on 13562, `0x3F00` on 3105, `0x3F01` on 2358, and `0` on 2. The
second dword is 0 on 15015 and 1 on 24584. The third word, read as a
big-endian float32, is finite and below 1e20 on 39597 chunks. The other two
are family 0, second word 1, third-word bytes `77 fb 9d a7`. No chunk is
`0x800` or `0x1000` bytes. No file contains `X3MM` or `MM3X`.

The `.x3m` save in
[docs/research/firmware-x3-dispatch.md](../research/firmware-x3-dispatch.md) writes a 16-byte
header whose first dword is `0x58334D4D`, then up to `0x80` records of
`0x1000`, each two `0x800` halves. **Static** there. An `.l6t` file is the
IFF layout above. No sample `.x3m` is local. Nothing here implements an
encoder.

## Recount

From a checkout that can see the main worktree's ignored archives:

```sh
python3 scripts/verify_pod_x3_parameters.py
python3 scripts/verify_pod_x3_parameters.py --execute-math
python3 scripts/execute_pod_x3_display.py
python3 scripts/execute_pod_x3_display.py --write
python3 scripts/execute_pod_x3_x87.py
python3 scripts/execute_pod_x3_x87.py --write
```

The first command exits 0 when the census JSON matches a fresh census. The
second re-executes the iteration-1 math and exits 0 when those bytes match.
The third re-executes the display harness and exits 0 when
`research/pod-x3-display.json` matches. The fourth regenerates that file.
The fifth exits 0 when `research/pod-x3-x87.json` matches a fresh owned-x87
run. The sixth regenerates that file. All six need the pinned archives. The
math commands also need Unicorn, the pinned GearBox and libSystem bytes, and
the pinned libm 0.2.16 helper. The x87 commands also need gcc on this
x86-64 CPU. Iteration 3 ran the x87 write and the x87 check. No USB, MIDI,
or audio device was opened. Vendor code was not run as a native process.
