# POD X3 parameter table

This page is the #508 catalogue for both tones of POD X3, POD X3 Live, and
POD X3 Pro. It records wire position, the ranges that are actually printed or
stored, the display conversions that were isolated, and where a value changes
with the model. It does not name every knob. A slot whose factory tones carry
a tag and a float is a parameter position. Which on-screen control that slot
is remains unverified unless a sentence below says otherwise.

The machine-readable census is
[research/pod-x3-parameters.json](../research/pod-x3-parameters.json).
Model ids and printed MIDI Values stay in
[research/x3-model-crosswalk.json](../research/x3-model-crosswalk.json) and
[research/x3-models.json](../research/x3-models.json). Those #502 files are
cited and not rewritten here. Firmware container, banks, and GearBox transport
are [docs/firmware-x3-dispatch.md](firmware-x3-dispatch.md).

Labels used below: **static** is a byte, hash, instruction, or manual sentence.
**Inferred** is a grouping. **Emulated** is a result from executing original
instructions in a CPU sandbox. **Unverified** is a runtime, name, or formula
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
| PODxt Live 3.01 table | [research/podxt-live-parameters.json](../research/podxt-live-parameters.json) | Comparison only. Its offsets are not X3 offsets. |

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
(`docs/firmware-x3-dispatch.md`, GearBox 3.72). **Static** in that decompile.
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
limit is stated in `docs/apple-tiger-math.md`. These results are **emulated**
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

Apple-only, because GearBox has no exported `_pow` and `FUN_00580bfd` keeps
its arguments on the x87 stack and was not called. **Emulated** Apple.
Windows pow, log, and floor remain **unverified**.

| Call | Result bytes |
| --- | --- |
| `_pow(2, 3)` | `0000000000002040` (8) |
| `_pow(10, -3)` | `fda9f1d24d62503f` (the 88.3.9 value 0.0010000000000000002 already pinned by the coefficient oracle) |
| `_log(2)` | `ef39fafe422ee63f` |
| `_floor(1.5)` | `000000000000f03f` (1) |

Not executed, so the formulas stay **static** decompile and **unverified** as
run results:

- `FUN_00456d50` walks 16-byte parameter records, interpolates 9-point tables,
  and computes `20 * log10` plus a `f2xm1`/`fscale` power. It also allocates.
  Running it whole is not a bounded math call.
- `FUN_00474c10` and `FUN_0047b9f0` are the same class of object-relative
  display code. `FUN_0047b9f0` mentions 10 Hz and 22000 Hz. That span is
  **static** in the decompile. It was not run.
- `FUN_005191a0` clamps to -120 dB outside ±0.999 and otherwise adds
  `20 * log10(1 - abs(x))`. **Static** decompile. Not run, because of the
  output pointers.
- Printed endpoints that are not a recovered formula: Gate Threshold CC 23
  says `0<>31=-96dB, 32=-96dB...127=0dB`. Gate Decay CC 24 says `0=.1msec`
  and `127=3000msec`. EQ frequency rows say non-linear and print no formula.
  **Static** manual text. The curves between the endpoints are **unverified**.

CPython, Linux libm, Wine, and the Variax coefficient CRT were not used as
this comparison.

## Comparison with PODxt Live 3.01

PODxt Live firmware 3.01, product `0x0003000A`, stores a 160-byte tone.
Controller `n` is payload byte `32 + n`. Encodings include `float7-nearest`,
`float14-nearest`, `float14-truncate`, `gate-db`, and `tempo-tenths`. The
table has 105 rows. **Static** in `docs/podxt-live-parameter-table.md`.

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
**.l6t** factory files are FORM/L6PA, not raw 0x800 tones. Their chunk map
was not walked. Nothing here implements an encoder.

## Recount

From a checkout that can see the main worktree's ignored archives:

```sh
python3 scripts/verify_pod_x3_parameters.py
python3 scripts/verify_pod_x3_parameters.py --execute-math
```

The first command exits 0 when the JSON matches a fresh census. The second
also re-executes the math and exits 0 when those bytes match. Both need the
pinned archives. The math command also needs Unicorn and the pinned GearBox
and libSystem bytes. This pass ran both writes against those local files.
No USB, MIDI, or audio device was opened.
