# POD X3 control matrix

The matrix covers POD X3, POD X3 Live, and POD X3 Pro. It has three layers,
because no one of them is a numeric knob grid for every model.

1. Product differences from Advanced Guide Rev E. **Static** document text.
2. Model-select Values from MIDI CC Reference Rev F, already joined to
   firmware ids in [research/x3-model-crosswalk.json](../../research/x3-model-crosswalk.json).
   **Static** as that file. This page does not rebuild it.
3. Which tone-record slots each factory model actually fills, in
   [research/pod-x3-parameters.json](../../research/pod-x3-parameters.json)
   under `blocks.*.tag_groups`. **Static** occupancy of the 756 unique-bank
   tones. A slot the factories leave empty can still exist in the editor.

Model Gallery Rev B is a prose card per model for all three products. It does
not print knob ranges. Chapter 5 of the Advanced Guide prints controls by
block and, for stomp, by Distortion, Dynamics, and Filter. It says amp tone
controls are individually crafted per model and does not print the curves.
Inventing a numeric range per model would be false precision. Those ranges
are **unverified**.

Manual pins, firmware pins, and the claim labels are in
[docs/reference/pod-x3-parameter-table.md](pod-x3-parameter-table.md).

There is no local X3 Pro firmware image. Pro rows below are the Advanced
Guide and the MIDI reference. They are not a firmware census.

## Products

| Control | POD X3 | POD X3 Live | POD X3 Pro | Source |
| --- | --- | --- | --- | --- |
| Tone 1 input | Guitar, Microphone | those, plus Aux, Variax, and the Guitar+Aux / Guitar+Variax / Guitar+Variax+Aux sums | Gtr 1, Mic 1, Line 1, Variax, Gtr 1+Gtr 2, Gtr 1+Variax, Gtr 1+Gtr 2+Variax, Gtr 2, Line 2, Mic 2, Guitar Stereo, Mic Stereo, Line Stereo, Digital Left, Digital Right, Digital Stereo | Advanced Guide, Inputs, 6•1. **Static.** |
| Tone 2 input | Same as Tone 1, Guitar, Microphone | the Live Tone 1 list as well | the Pro Tone 1 list, plus Same as Tone 1, with the restrictions below | Same page. **Static.** |
| Stereo lock | not described on this page | not described on this page | Stereo Tone 1 sets Tone 2 to Locked For Stereo | **Static.** |
| Analog restriction | not described | not described | no simultaneous input from more than one analog input per channel strip | **Static.** |
| Digital input | not described | not described | S/PDIF or AES/EBU, only one digital input active | **Static.** |
| Variax jack and global control | not on this page | Enable or Disable Global Control | same | **Static.** |
| MIDI channel | not on this page | 1–16 or Omni | same | System page 2, 6•6. Tone 2 uses the next channel. **Static.** Wrap from 16 to 1 is **unverified**. |
| FX Loop | not on the Live/Pro loop page | Send -80 to 0 dB, Return 0 to +24 dB, Mix 0–100 percent, Config Pre or Post | same | Chapter 5, 5•17. **Static.** |
| Loop ownership |  | on for only one tone; enabling one forces the other off; an empty loop is disabled | same | **Static.** |
| Master Volume | not saved in a preset; also sets the headphone level | same | same | Controls chapter. **Static.** |
| Mstvol | not described as a Live/Pro output choice | chooses whether Master Volume affects the 1/4 live outs, the XLR outs, or both | same | Outputs pages. **Static** as the guide's Live and Pro wording. |
| Compsw | not the Live-only sentence | Comp footswitch controls COMP, AMP, LOOP, or VERB | not that sentence | **Static.** |
| Loopsw | FX Loop footswitch of an optional FBV can be COMP, AMP, VERB, or DUAL | not the X3/Pro sentence | same as POD X3 | **Static.** |
| Pedal 1 | optional FBV | built-in pedal, and some FBV units | optional | Chapter 5 volume section. **Static.** |
| MIDI CC tone toggle and Dual Tone | no Live/Pro mark on CC 66 or CC 67 | CC 66 Tone 1 or 2 Toggle, CC 67 Dual Tone Enable, both 0–127, TX and RX | same column as Live | MIDI CC Reference Rev F hardware table. **Static.** |
| Desktop MIDI | the hardware table's X3 column is Live/Pro, not the desktop Bean |  |  | Do not treat a blank Bean cell as a tested absence beyond the column heading. **Static** as the heading. |

Output modes (Studio/Direct, Combo Front, Combo Pwramp, Stack Front, Stck
PwrAmp) and the Lows, Focus, and Highs trims are printed for all three
products. Tone 1 and Tone 2 each have an On/Mute and a Pan on both output
pages. **Static.**

## One CC space, two manuals

Live and Pro hardware use one CC number for both tones. The guide adds the
next MIDI channel for Tone 2. GearBox software, in the same Rev F book, has
no tone toggle. Its Dual Tone note says only Tone 1 receives incoming MIDI
while Dual Tone mode is on. **Static.**

Conflicts that must stay split:

| CC | Live/Pro hardware | GearBox software |
| ---: | --- | --- |
| 66 | Tone 1 or 2 Toggle, 0–127 | Amp Model Bank Select, 0–2 |
| 67 | Dual Tone Enable, 0–127 | Cab Model Bank Select, 0–1, with a note that 2 means preamps |
| 44 | Wah Model on the hardware table | not the GearBox wah row |
| 91 | not the hardware wah row | Wah Model Select, 0–7, eight names |

The rest of the shared hardware rows that the Live/Pro column marks, read
from Rev F and not retyped as a second model table, include the amp, cab,
stomp, mod, delay, and reverb selects, the tone and effect parameters, gate,
compressor, EQ, wah position, volume pedal, tempo, and the FX Loop and Live
Out rows. EQ frequency rows are labeled non-linear and print no formula.
Gate Threshold prints the -96 dB and 0 dB ends. Gate Decay prints 0.1 ms and
3000 ms. **Static** endpoints.

`FUN_004e9fb0` is the only code load of the float -96 (`fld dword [0x608FEC]`,
bytes `00 00 c0 c2`). **Static.** With the direction flag set, input byte `n`
from 0 through 96 stores `-n` dB. Byte 0 stores -0, little-endian float32
`00000080`. Bytes 97 through 127 store -96 (`0000c0c2`). With the flag clear,
0 dB stores byte 0, -1 stores byte 1, and -96 stores byte 96. **Emulated**
for bytes 0 through 127 and for each decibel from 0 through -96. The manual
plateau `0<>31=-96dB, 32=-96dB ... 127=0dB` is a separate sentence. This
function's map is the linear clamp above. Linking the function to CC 23 is
**inferred** from the shared -96 dB constant.

GearBox.exe has no float32 or float64 3000. The one `push 0xBB8` is at
`0x574017` and calls `FUN_004032b0` (`WaitForSingleObjectEx`). **Static.**
That argument is a wait timeout. Display format `0x1013000` in `FUN_00473990`
prints about `0.1 + 14.9 * f`. **Static** decompile, and a different range
from 0.1–3000 ms. The decay curve between the printed endpoints remains
**unverified**.

Delay Param 5's transmit mark in a text extraction of that page is a
lowercase v, unlike the other check marks. The cell was not confirmed from
the PDF drawing. TX for that one row is **unverified**. RX is marked.

## Chapter 5 controls

These are the printed controls. They are not yet wired to tone-record bytes,
except where the parameter table says a position was found.

| Block | Printed controls |
| --- | --- |
| Amp + Cab | Type (guitar, bass, preamp), model, Cab, Mic, Room, Bypass Volume. Cabs change with the amp. **Static.** Which bytes are cab, mic, room, and bypass is **unverified**. Word 59 is only a candidate. |
| Guitar amp tone | Bass, Mid, Treble, Pres, Drive, Vol. |
| Bass amp tone | Bass, Lo Mid, Hi Mid, Treble, Drive, Vol. No Presence. |
| Preamp tone | Bass and frequency, Lo Mid and frequency, 1x/10x, Hi Mid and frequency, 1x/10x, high-pass, and five shelving or peaking level/frequency pairs. |
| Stomp | Select, then the Distortion, Dynamics, or Filter list in chapter 5. The list is longer than four knobs. Factory tones leave unused tag slots at 0. |
| Mod, Delay, Reverb, Wah | Select, then model-dependent parameters. The guide does not print a numeric grid. Wah position is the pedal. |
| Volume | Min, Max, Config Pre or Post. Chapter 5, 5•16. |
| EQ | Selected from the Home page in the tutorial. Four bands are the shape implied by the MIDI EQ frequency rows. `FUN_0047b9f0` is virtual slot `+0x154` of vtable `0x5C43A0`, control type `0x2000014`, object size `0x1ec`, constructed by `FUN_0047b510` from `FUN_004765d0`. **Static.** The hertz table on the parameter page is **emulated** under Unicorn's x87 helpers. The on-screen name of that control is **unverified**. |
| Gate and compressor | Present as processing blocks and as footswitch assignments. Threshold and decay endpoints are the MIDI notes above. |
| FX Loop | Live and Pro only. Ranges in the product table. |

The six amp tag slots line up in count with the six guitar knobs, and the
preamp signatures use higher tag indexes (6 through 11) that the guitar
signature leaves unused. That grouping is **inferred**. GearBox.exe has no
ASCII or UTF-16 "Lo Mid", "Hi Mid", "Presence", or "Decay". The 558 `.l6t`
files have none of those, and none of "Gate", "Treble", "Bass", or "Drive".
**Static** searches. `FUN_004551c0` writes tags `0x3F100001`, `0x3F100003`,
`0x3F100005`, `0x3F100007`, `0x3F100000`, `0x3F100002`, `0x3F100004`, and
`0x3F100006`, in that order, with float bits `0x3F000000`, when the model
word is not `0x020C0002`. **Static** decompile. No string is attached to
those stores. The names of indexes 0 through 11 remain **unverified**. The
Advanced Guide preamp sentence lists printed controls. It is printed text,
not an index map.

## Per model

Select Values, gallery section, and PODxt id, when one exists, are one row
per firmware model in `research/x3-model-crosswalk.json`. 218 rows. 206 have
a printed POD X3 Value. Twelve do not: Dynamic Dly, Barberpole Phaser,
Pattern Tremolo, Octisynth, Pitch Vibrato, Dimension, Script Phase, Voice
Box, Vocoder, Q Filter, Frequency Shifter, and V Tron. No Amp is MIDI Value
78 and has no gallery heading. V Tron has neither. **Static** in that file.

Factory slot signatures, with every model id and tone count, are
`tag_groups` in the parameter JSON. The amp and preamp split is:

- 71 amps share tags `4, 2, 1, 0, 3, 5` (555 tones).
- 21 amps share tags `4, 1, 0, 3, 5, 2` (58 tones): 1974 Rock Classic,
  1968 Flip Top, 1972 Amp 360, Line 6 Sub Dub, 1965 Brit Class A 100,
  Line 6 Tube Preamp, 2002 Studio Tone, 1978 Stadium, 1967 Motor City,
  1975 Alchemist, 1998 Adam and Eve, 2003 Jaguar, 1973 Hiway 100,
  1967 Silverface Bass, 1989 Eighties, Line 6 Classic Jazz,
  Line 6 Brit Invader, Line 6 Frankenstein, 1969 British Major,
  2003 California, 1968 Brit Bass.
- Preamp Modern and Console share one signature. American Classic and
  Vintage share another. Vintage UK and Lo-Fi each have their own.

Stomp has 15 signatures, mod 11, delay 5, reverb 2, wah 1. Reverb's second
signature includes `0x02040002` on 130 tones. That id is not in the X3 model
name list. See the parameter table.

Catalog models that never appear at the factory model word are outside those
groups. Absence from the 756 tones is not absence from the editor.

## What this matrix is not

It is not a GearBox edit-page dump, not an X3 Pro firmware dump, and not a
statement that the printed family knobs are the bytes at those tags. The
parameter table keeps those as unverified on purpose.
