# Tyler Variax 2.23 static audit

This is the firmware side of [#473](https://github.com/guirossibrum/VariaxWorkbench/issues/473)
for James Tyler Variax, Variax Shuriken and Variax Standard. Addresses in the
archive, the DSP's loaded word addresses, and runtime flash addresses are
different coordinate systems. The findings below come from local files.
Execution of the same handlers is recorded in
[jtv-handler-emulation.md](jtv-handler-emulation.md).

## Container and first load image

The source is the local Line 6 `TylerVariax_2.23.vxf` archive. It has one
FORM/L6FF envelope, one HEAD, three `dinf` records and one `data` chunk.
HEAD declares format `0x00010000`, version `0x02230000`, and product
`0x00070005`. Its compression code and image-length field are zero. The
16-byte MD5 field and 16 reserved bytes are all zero. The 466,928-byte data
chunk is stored directly. The [3.10 container profile](firmware-container.md)
requires compression code 1 and a matching MD5, so the existing inspector
rejects this archive. The research parser checks its full SHA-256 for
reproducibility.

| Region type | Offset in data | Length | Static evidence |
| --- | ---: | ---: | --- |
| 0 | `0x00000` | `0x13FF0` | DSP56300-compatible 24-bit load records, additive checksum and padding |
| 2 | `0x13FF0` | `0x1E000` | DSP56300-compatible code at the front, checksummed sub-blocks and table candidates |
| 1 | `0x31FF0` | `0x40000` | 60 sector-aligned and five packed programs, each with a verified checksum |

The three regions cover the chunk exactly. Every `dinf` declares version
2.23. The archive contains one declared product and has no per-model image
directory in the container. The bank-directory selector demonstrates
variant-specific data in that image. The host product grouping and
the separately identified subtypes are documented under
[Product applicability and variant data](#product-applicability-and-variant-data).

Type 0 has 144 records with the same three little-endian 24-bit header
fields as the 3.10 main loader. There are 119 records with tag 0, eight with
tag 1, and 17 with tag 2. The terminator declares entry `0x15B8`, covered by
a tag-0 load. The sum of the little-endian 24-bit words up to and including
the terminator, reduced modulo `2^24`, matches the trailer word
`0x11E452` at byte `0x13E7B`. The next 370 bytes are all FF. This verifies
the type-0 checksum. The loader shape and coherent decoding support
the DSP56300-compatible interpretation. The exact fitted part remains
unverified. The firmware flash-write helper at `P:0x28D0` supplies base
`0x00C000` and writes its own expected checksum and word count near
`0x01FFFF`. The archive's type-0 checksum trailer and that flash writer's
metadata are distinct structures.

The [container index](../../research/jtv-223-container.json) lists each
record's file offset, destination word address and payload fingerprint.
Reproduce it with:

```sh
python3 scripts/map_jtv_container.py /path/to/TylerVariax_2.23.vxf \
  --check research/jtv-223-container.json
```

## MIDI and SysEx dispatch

The type-0 program was decoded with the DSP56300 toolkit v1.0.0 at
`aab3649fc452daf03da8b5e36fdc0c308d874101`, using contiguous tag-0
loads as little-endian 24-bit words at their loader destinations.
Near `P:0x30E0`, the receiver splits a status into its high and low
nibbles. It checks the configured low nibble before forwarding Program
Change at `P:0x3105` or Control Change at `P:0x310A`. The F-status
branch at `P:0x3108` reaches the SysEx parser at `P:0x31B2`. The
receive and send helpers are `P:0x3156` and `P:0x3123`.

After a universal `0x7E` lead byte, the parser tests the addressed ID
against broadcast `0x7F` and `X:0x14C5`. Other IDs are replaced with
`0x6E` in this path. It then requires sub-IDs `0x06 0x01` and
terminator `0xF7`. The `0x6E` path uses the Line 6 header with a
`0x6E` command at `P:0x378D`. The other accepted IDs use the universal
reply at `P:0x37AD`, which emits three prefix bytes, nine words from
`Y:0x10F4`, four from `Y:0x1101`, and the terminator. This is a
17-byte frame on that branch. The exact dynamic values in the reply
need individual provenance. The invalid-terminator branch at
`P:0x31DE` branches to itself in the file.

The manufacturer branch combines three bytes and tests `0x00010C`.
Family byte `0x07` leads to the member filter (`0x00`, `0x01`,
`0x04`, `0x05` accepted), then the comparison chain at `P:0x3230`.
A separate non-`0x07` branch at `P:0x31FE` checks **Y memory** for
value 1, consumes three bytes unless it sees an early terminator, then
tests for `0x6E`. It sets `Y:0x0DAB` and calls `P:0x2F8C`.
The code at `P:0x31FE` does not compare the incoming family byte to
`0x01`.

The [dispatch index](../../research/jtv-223-dispatch.json) reconstructs
all 41 compared opcode values from the comparison and branch words.
`0x32` and `0x50` compare equal and directly unwind at `P:0x378B`.
An unrecognized value also unwinds there. The `0x52` and `0x75`
selector subtables contain six and eight entries respectively. The
`0x7F` handler uses inline comparisons for subtypes 0 through 8.

```sh
python3 scripts/map_jtv_dispatch.py /path/to/TylerVariax_2.23.vxf \
  --check research/jtv-223-dispatch.json
```

## Stored programs and tables

Type 1 spans 64 consecutive 4,096-byte sectors. Sectors 0–59 hold
3,276-byte named programs followed by FF padding. The last four sectors
are a separate packed group of five 3,276-byte `89` programs. They begin
at type-1 offsets `0x3C000`, `0x3CCCC`, `0x3D998`, `0x3E664` and
`0x3F330`. Four trailing bytes remain after the fifth program. The
last program's checksum is at `0x3FFF9`, inside the program.
All 65 programs pass the same check. The first 1,091 little-endian
24-bit words sum modulo `2^24` to the checksum at program byte
`0xCC9`. The 18-byte name at byte `0x9F9` is stored with bytes
reversed within every word. The packed programs are outside the
ordinary 0–59 slot writer's bounds. Their runtime selection path
remains unverified.

Both the name field and
the 3,276-byte extent match the [3.10 factory format](factory-extraction.md).
That agreement leaves field-by-field compatibility unverified.

The nine groups of five at sectors 10–54 have a common name stem within
each group and descend from suffix 5 to 1. The group at sectors 5–9 also
has that pattern, making ten named groups. Sectors 0–4 duplicate
individual programs elsewhere, and sectors 55–59 include three differently
named programs and two duplicates. These are archive groups.

The type-0 Y load contains two 22-entry bank directories, at
`Y:0x1B1A` and `Y:0x1BC1`. Each entry is an 18-byte field terminated
by NUL and padded. The first has Custom banks and F-/U- pairs for the
ten classic names. The second includes User I–IV and Shuriken, Jazz,
World and Twang banks. At `P:0x3AB0`, values 6 and 7 of `Y:0x0757`
select the Shuriken-style directory. The branch copies 132 words to
`Y:0x0D23` and calls `P:0x2810` to persist that directory. Other
values select the classic directory. `P:0x2822` reads 132 words back
from the same SPI address, `0x008000`, into the reply's RAM table.
This establishes the firmware branch and table sizes. The host mapping
from product variants to this setting remains pending.

The firmware's read check at `P:0x288D` sums `0x443` packed words,
then `P:0x28A2` compares against the word at slot base plus `0xCC9`.
The read and store paths compute a flash address from `0x040000` and
the slot index shifted by 12. This is a firmware address expression,
separate from the region's offset in the container. The load path at
`P:0x54AC` takes the verified record into `Y:0x1117` and requests
`0x444` words. On checksum failure it writes `0x10` to `Y:0x1118`
before continuing through its common apply path.

Type 2 has six `0x5000`-byte blocks. The first starts with coherent
DSP56300 instructions. A candidate base of `P:0x0300` makes the first
two absolute loop endpoints land on their loop bodies and calls
`0x07A5` and `0x07AE` land on local setup routines. The same front
sequence in the type-0 image is explicitly loaded at `P:0x0300`, with
different absolute calls. The archive sector stores a little-endian
count of `0x4CB` words at `0xFFE` and the checksum `0xA2B28F` at
`0xFFB`. This equals the sum modulo `2^24` of exactly 3,681 bytes of
little-endian program words. The validation routine at `P:0x2842` reads
the count and checksum from the corresponding SPI addresses
`0x022FFE` and `0x022FFB`. The stage path at `P:0x3030` copies the
code from `0x022000` to X-memory staging with `0x0300` as the
destination header, then uses the port handshake at `P:0x3067`.
This supports a second DSP56300-compatible execution context. The
physical processor count and model remain inferred. In that image,
the loop at `P:0x0339` branches on three high bits read at
`Y:0xFFFFD1`. The `P:0x034E` branch decodes a 16-word block from
`X:0x37F80` with alternating XOR masks and acknowledges via
`Y:0xFFFFD0`. The branch at `P:0x057F` reads from `X:0x37F90`
and performs multiply-accumulate and filtering operations. These
are internal port-driven paths. The external MIDI/SysEx parser
documented here is in the type-0 program. The peer transfer ranges and FIR loops are mapped under
[Peer DSP acoustic coefficient layout](#peer-dsp-acoustic-coefficient-layout).

Blocks 1–5 start with their selector as a big-endian 24-bit word,
then contain 6,176 more words and FF padding. The six acoustic
programs in sectors 0–59 (including a duplicated slot) set the acoustic
marker at `Y:0x137C` and use selectors 1–5 at `Y:0x137D`. The apply path at
`P:0x533D` checks that marker and calls `P:0x51EA`, which scans five
selector words at `0x027000 + i * 0x5000` and transfers 386 groups of
16 words from the selected payload. This matches the archive stride
and the payload length after the prefix. The tuning path has a
runtime six-word lookup at `Y:0x07DA + 6 * selector`; its apply routine
at `P:0x54D0` caps the selector at 11 before looking up the values.
`P:0x27B7` builds this table by copying 72 words (12 tunings × six
strings) from one of three initialized directories at
`Y:0x19C4 + 72 * profile`. It copies three name words per entry from
`Y:0x1A9C`, `Y:0x1AC6` or `Y:0x1AF0` into six-word fields starting
at `Y:0x06E9`. The first directory is selected for configuration
values 1, 3 and 5. The third (with USER I–IV) is selected for 6 and 7.
Other values select the middle directory. The program index records
all 36 names and their six signed semitone offsets. A signed word
represents semitones on the scale `12 / 2^23`; the archive values
agree with integer offsets to within one source LSB. The Drop D entry
anchors string order from treble to bass.

`0x54` changes the six leading string-level words beginning at
`Y:0x0699`. Its persistence counterpart `0x56` shares `P:0x27AA`
with the tuning write. The helper erases sector 4 and passes 152
words starting at `Y:0x0699` to the settings writer at SPI address
`0x004000`. The restore path reads back all 152 words and copies 72
tuning words into the live tuning directory. Thus the persistence
boundary covers more than the six string levels.

The [program index](../../research/jtv-223-programs.json) records the
sector offsets, names, identical-program groups and table boundaries.

```sh
python3 scripts/map_jtv_programs.py /path/to/TylerVariax_2.23.vxf \
  --check research/jtv-223-programs.json
```

Within the first type-2 block, five smaller records start at `0x1800`
and repeat every `0x700` bytes. All five have an independent checksum.
Sum big-endian 24-bit words across the first `0x6FC` bytes including
padding, reduce modulo `2^24`, and compare against the three-byte
big-endian word there. A zero byte follows. The first `0x549` bytes
contain the non-padding extent in each record. Type-2 record words
1–13 match words 37–49 of the corresponding acoustic program in
sectors 45–49 after endian conversion. The agreement identifies the
five profile relationships. The rest of each record needs a field map.

## Private disassembly reproduction

Pass the local DSP56300 decoder named above and a fresh directory under
the ignored firmware analysis tree. The script writes disassembly there.
The remaining ranges in the type-2 first block include data lacking a
verified runtime mapping. Type 1 is inventoried as data.

```sh
python3 scripts/map_jtv_disassembly.py /path/to/TylerVariax_2.23.vxf \
  --decoder /path/to/dsp56300-disasm \
  --private-output 'analysis/decompiled/firmware/Tyler Variax 2.23/reproduction'
```

## Handler first pass

The table describes static branches and direct effects. A dash means
the listed branch has no identified reply. Opcode values in the table
are hexadecimal. Effects reached through a
helper whose role remains unknown are called out in the row. This is an
entry-point inventory, with transitive side effects and solicited versus
deferred replies still open where identified below. Addresses are P-space
unless prefixed with X or Y.

The common Line 6 reply helper `0x3830` emits six header bytes.
`0x3142` emits six nibbles per 24-bit word, low nibble first.
`0x319C` reconstructs a word from six inputs masked to four bits.
`0x3123` uses a 64-position queue with one position reserved to
detect a full queue. It calls `0x52EC` and rechecks while full. That loop
has no timeout counter of its own.

| Op | Entry | Static action | Reply |
| --- | --- | --- | --- |
| `14` | `3232` | Decodes two words into `Y:1541–1542`, then passes through `5637` to `X:21D3–21D4`. | — |
| `18` | `323F` | Checks F7. Selector 0 queries `Y:0757`; selector `55` changes it and calls the persistence helpers. The value also selects the bank directory on the `62` path. | One value as the first byte after the header |
| `19` | `3264` | Reads selector and next byte. Selectors 0–4 and 5–9 use different `Y:10E4–10ED` table paths and queue different operations. | `6E` identity-style reply precedes selection |
| `1A` | `32A2` | Compares four saved bytes against `X:2841–2844`. | A Boolean value after the header |
| `1B` | `32C3` | Tests F7. Reads two six-word windows from `Y:07DA + 6s` and `Y:06E9 + 6s`; no selector bound in this branch. | `1B`, echoed selector, 72 nibbles |
| `1D` | `32FC` | Assembles six three-byte big-endian values into `Y:146A–146F`, then consumes a byte. | — |
| `1E` | `3319` | Reads the six values at `Y:146A–146F`, three output bytes each. | `1E` plus 18 bytes |
| `1F` | `3321` | Reads four live version digits at `Y:1101` and four values at `X:2841`. | `1F` plus eight bytes |
| `21` | `3329` | Sets `Y:0861` before validating F7. Reads a stored-program byte window with start/end clamped to at most `0xCCB`; no relative-order check seen. Packs seven input bytes into groups of eight output bytes. | `21`, slot, start/end/extent as 24-bit nibble words, packed data |
| `2A` | `3345` | Writes requested bit 0 to `X:14CA`. Transition to 1 also sets `Y:0862`. A trailing byte is consumed. The flag is tested before unsolicited sends at `380F` and `3819`. | — |
| `2D` | `3358` | Parameter 0 checks the saved program checksum against the current calculated checksum. | `2D 71` if equal, `2D 66` otherwise |
| `32` | `378B` | Direct unwind. | — |
| `36` | `337E` | Sets `X:150D`, consumes a byte and calls `40C7`. | Helper's full effects unverified |
| `37` | `3385` | Writes `Y:113B` and `X:150B`, consumes a byte and calls `40C7`. | Helper's full effects unverified |
| `3C` | `3393` | Decodes count then offset. On F7, reads from `Y:1117 + offset`. No count or offset comparison in this handler. | `3C` plus six nibbles per word; a 1,092-word request yields 6,560 frame bytes by instruction count |
| `3D` | `33BD` | Overwrites two six-word windows using a selector, then calls `27AA`. The first window goes to two RAM copies. Calls the transmit terminator before the persistence helper. | Frame with `3D` after the helper |
| `40` | `33F7` | Sets `Y:1118`, consumes a byte and calls `55F4`. | — |
| `41` | `3404` | Reads `Y:0002` and calls the word reply helper. | `41` plus six nibbles |
| `43` | `340E` | Writes count words at `Y:1117 + offset` before testing F7. No count or offset comparison in this handler. On success recalculates the checksum, calls `5314`, then takes the shared ACK path. | `71` on F7; `66` otherwise |
| `48` | `3433` | Tests F7, reads `X:150C`, the selector used by the tuning apply routine. | `48` plus one byte |
| `4C` | `344B` | Stores one byte at `X:146B` and consumes another. Takes the reply branch only if `Y:0C8B == 1`. A 3.10-style bypass interpretation remains unverified. | Conditional `6E` identity-style reply |
| `4E` | `345E` | Selector 1 consumes another byte and calls the session-gated output helper via `3938`. | Conditional Control Change path with control value `4F` |
| `50` | `378B` | Direct unwind. | — |
| `52` | `3471` | Reads a subselector. 1–3 update three Boolean locations when the input is below 2. Subselector 4 decodes six signed two-nibble tuning values, checks −12 to +12, then calls `1601`. Subselector 5 updates `Y:0754` and `Y:0860`, then calls `2FB5`. | Subselector 0 returns `52`, three values and four zeros |
| `54` | `353B` | Writes six nibble-coded words into `Y:0699–069E`, then consumes a byte. | — |
| `55` | `354D` | Accepts values below 2 and sets `Y:0C8B`. Updates relay/session-related flags and calls `45B9`. | `6E` identity-style reply |
| `56` | `3570` | Consumes a byte and calls `27AA`, shared with the `18` and `3D` persistence paths. | `71` from the shared ACK path |
| `57` | `3578` | Consumes a byte, then reads the same six words written by `54`. | `57` plus 36 nibbles |
| `5D` | `35A1` | Calls `3A61`; validated staged data can reach `28B5`, which checks a checksum before erase/program. | `71` or `73` at handler level |
| `60` | `35A8` | Calls `37D4`; receives words into staging RAM and compares a received field before calling the same flash helper. | `71` or `73` at handler level |
| `61` | `35AF` | Reads slot and terminator. For F7 and slot below 60, recalculates the working checksum and calls `282A` to program a slot sector. The helper calls `2793` with sector `0x40+slot`, then writes `0x444` words to the slot base. | `71` even on the local invalid-slot or bad-terminator branch |
| `62` | `35D4` | Calls `3AB0`. Selects one of two 22-name bank directories, stages and calls the directory write path before processing the remaining input. | Result-dependent `71` or `73` |
| `67` | `35DB` | Calls `3AE9` and the shared parser at `3B14`; reaches the post-reply helper `3A3F`. | Result-dependent `71` or `73`; parser side effects incomplete |
| `69` | `35E2` | Selector 1 reads six words, four live version digits, and fixed/table fields. | Structured `69` reply |
| `6A` | `35F1` | Selector 1 reads two words beginning at `Y:1110`. | Structured `6A` reply, two three-byte values |
| `6B` | `3600` | Selector 1 reads no memory values in the reply helper. | `6B 02 78 79` |
| `6D` | `360F` | Tests F7, maps the saved program index through `54A1`, divides by five and returns a six-word name from `Y:0D23`. | `6D` plus 18 bytes |
| `6F` | `361D` | Selector 1 reads eight consecutive flash bytes starting at address 0. | `6F 02`, 16 nibble bytes and two nibble bytes of the sum |
| `75` | `362A` | Reads a selector and dispatches 0–7 to the field-read table. Out-of-range values get the echoed selector only. | `75`, echoed selector, and two value bytes for selectors 0–7 |
| `7B` | `36BB` | Writes 30 decoded words to `X:16FF` before checking F7. | `66` on bad terminator |
| `7F` | `36D0` | Subtypes 0–2 write two header words and 29 words per selected record; types 3 and 4 write different 12-word blocks. Type 5 writes six words to `Y:153A`, type 6 writes one to `Y:1342`, type 7 writes two to `Y:1480`, and type 8 writes one to `Y:1482`. Some paths call guarded apply helpers. | `66` on bad terminator; otherwise invokes the checksum helper |

The `0x3C` size is conditional on that many loop iterations. The
bus response to out-of-range memory operands, zero-count loop behavior,
and full-TX-queue timing remain unverified. An ACK from the store branch
does not establish that a flash write occurred. Flash fault recovery and
physical memory geometry remain unverified.

Universal identity draws a 3.10-incompatible product member from the
loader's initialized table. The initial data includes a manufacturer
ID of `0x00010C`, family `0x0007`, member `0x0005`, and revision
digits for 2.23. The path through `0x378D` can also be called by
manufacturer-specific handlers. `0x380F` emits unsolicited `0x28`
when the session flag is set, and `0x3819` can emit a Control Change.
This pass did not exhaustively enumerate asynchronous send sites.

The handler [call-site index](../../research/jtv-223-handlers.json) records
direct branches with link in the dispatcher ranges. Tail jumps, helper
transitivity and indirect destinations are outside that index.

```sh
python3 scripts/map_jtv_handlers.py /path/to/TylerVariax_2.23.vxf \
  --decoder /path/to/dsp56300-disasm --check research/jtv-223-handlers.json
```

## Opcode history from Variax 300/600 3.10

The [comparison index](../../research/jtv-223-opcode-history.json) intersects
the 39 active cases here with the 46 non-return cases in the
[3.10 dispatch index](../../research/variax-310-dispatch.json). There are
24 shared values, 15 active only in the 2.23 family-07 chain, and 22
active only in 3.10's table. Universal identity and CC/Program Change
have separate entry paths in this comparison.

| Classification | Evidence |
| --- | --- |
| Same core structure | `2A` keeps bit 0 as a session/output flag. `3C` still reads a count/offset window from the working buffer. `43` still writes a count/offset window before its terminator check. `54`, `56`, and `57` retain a six-value set/persist/get sequence. |
| Changed behavior with the same value | `2A` also sets a relay-related flag on transition to 1. The `61` entry uses the 2.23 slot writer, distinct from 3.10's spare-sector flow, and returns the local ACK even when the slot or terminator check prevents the call. `4C` has a conditional identity-style reply in 2.23. |
| New active values | `21` is a stored-byte range read, `2D` checks the working checksum, `52` has a tuning-setting branch, and `7F` updates typed parameter groups. The index lists the remaining new values. |
| Values absent from this chain | The 3.10 difference upload `3B`, stored-slot read `44`, bank-name write `6C`, and reset `7D` have no active case at those values. This comparison does not establish whether another command supplies the corresponding function. |
| Semantics pending | The rest of the shared values need side-by-side tracing beyond numeric overlap. |

The Workbench HD 2.15 sender inventory is tracked in
[#472](https://github.com/guirossibrum/VariaxWorkbench/issues/472).
Sender-to-handler matching, including selectors, response widths, and
model applicability, remains pending its delivery.

```sh
python3 scripts/map_jtv_history.py /path/to/TylerVariax_2.23.vxf \
  --check research/jtv-223-opcode-history.json
```

## Workbench HD factory data cross-check

The Windows Workbench HD 2.15 install resource
`Workbench HD/res/FactoryPresets.bun` is a separate host-side archive.
Its WB2B bundle has 12 WB2K banks and 60 WB2P programs. All 60 INAM
fields match firmware type-1 slots 0–59 in order. This independently
confirms the 12 groups of five for this factory bundle.

Every host program contains three five-parameter pickup groups, an
11-parameter BODY group, six STRG parameters, seven ALTT parameters,
13 PIFX parameters and one SYST parameter. Four integer BODY parameters
match the firmware record exactly across all 60 joined programs:

| Host BODY parameter index | Firmware word | Byte offset | Working-buffer address |
| ---: | ---: | ---: | --- |
| 8 | 999 | `0xBB5` | `Y:0x14FE` |
| 1 | 1000 | `0xBB8` | `Y:0x14FF` |
| 3 | 1002 | `0xBBE` | `Y:0x1501` |
| 4 | 1003 | `0xBC1` | `Y:0x1502` |

The host model IDs are 32 bits. Joining the same 60 factory programs
gives 23 distinct BODY parameter-0 IDs with a one-to-one association
to the word at `Y:0x1544` (program word 1,069). Across the three pickup
positions, all 32 distinct PUP parameter-0 IDs have a one-to-one
association to the corresponding words at `Y:0x14A0–0x14A2`.
`P:0x36D6` writes these words in the live pickup record branch.
The script emits both crosswalks from local inputs. The BODY word is
an observed factory-record association. Its runtime use as a selector
remains unverified.

PUP parameter 1 supplies the three enable Booleans. Their joint value
matches the stored selector at `Y:0x14FD` in all 60 programs. Selectors
1, 2 and 3 correspond to PUP1, PUP2 and PUP3 alone. Selectors 4, 5 and
6 correspond to pairs 1+2, 1+3 and 2+3. The sample does not establish
codes for all-off or all-on. `P:0x3EDB` uses this same selector to choose
pickup branches. The three 29-word blocks beginning at `Y:0x14A6`
are written by the `7F` pickup branch and read by the six-string
apply path at `P:0x41D0`. Pickup position, angle, level and the
electric body filter coefficients still need field-level provenance.
These are factory-data comparisons. Sender matching remains with #472.

```sh
python3 scripts/map_jtv_factory_crosscheck.py /path/to/TylerVariax_2.23.vxf \
  /path/to/FactoryPresets.bun
```

## Flash and code-load call chains

These observations describe the archived control flow. SPI offsets and
loop limits below are firmware operands. Actual part geometry,
interruptibility and power-loss behavior remain unverified.

| Static call chain | Boundaries and effects |
| --- | --- |
| `61 → 282A → 2793 → 2677` | For accepted slot/terminator, the slot writer sends a byte-program at the destination base, invokes the sector erase for `0x40 + slot`, then calls the packed-word program helper for 1,092 words. This path addresses the selected sector directly. The handler also reaches the same `71` on bad slot/terminator. |
| `56 → 27AA → 2793 / 25FB` | Erases sector 4, then calls the settings writer. The outer handler emits `71` after the helper returns. |
| `60 → 37D4 → 28B5` | Sets the code-load flag through `3B0D` before validating the entire message. Stages a counted word stream, computes the sum over the data words, and compares against the received final word after testing F7. On success it calls the main image writer with `Y:0x030000`, delays, and emits `71`; otherwise it emits `73`. Both branches enter the restart helper. |
| `5D → 3A61 → 3B14 → 28B5` | Calls the packed-stream receiver in staging mode with image base operand `0x00C000`. Reorders the staged words and calculates an additive sum, consumes a byte, then calls the main image writer if the receiver returned 1. The eventual `71` reflects that local parser result. |
| `62 → 3AB0 → 2810 / 3B14 / 27AA` | Writes the selected bank-directory defaults before the packed-stream parser runs. Calls the parser in flash-write mode with base operand 4. Sends `71` or `73` from its return value, rebuilds the tuning defaults and writes settings, then enters the restart helper on both paths. The exact relationship between the incoming stream coordinates and the archive's packed `89` tail remains unverified. |
| `67 → 3AE9 → 3B14` | Calls the shared parser in flash-write mode with base operand `0x022000`, then emits `71` or `73` and enters the restart helper on both paths. This is the same address used by the peer-image reader. |

`P:0x3B14` rejects a calculated final sector above `0x7F` before
processing the packed stream. It reconstructs 8-bit data from 7-bit
inputs, accumulates per-chunk check evidence, and stages words in RAM.
In write mode, the accepted chunk-header path at `P:0x3D37` walks the
affected sectors and calls `P:0x2793` on the newly crossed sectors
before emitting a chunk `7F` frame. At `P:0x3CD5`, `0x3CE2` and
`0x3CEF` it programs complete words as three byte writes, then a separate
final path can flush bytes up to the bound at `0x080000`. The final
accumulated check is at `P:0x3DE5`, after these writes. A later failed
check can therefore follow erase or program effects. An early F7 can
return zero from the parser. Its intermediate error path emits `6E`
and rolls back parser state before retrying, with `73` after the
recorded retry counter reaches 3. This does not imply rollback of
previous flash effects.

The shared main writer at `P:0x28B5` compares the sum of the first
count-minus-one staged words before erasing sectors 12–31. It calls
`P:0x2677` at base `0x00C000` and writes the checksum and data-word
count near `0x01FFFF`. Its final sum loop reads staging Y memory.
It is a staging consistency check, with no flash read-back on that path.
Both the pre-write and post-write mismatch branches reach the debug
instruction at `P:0x2910`. The physical effect of that instruction
depends on debug configuration.

`P:0x2793` shifts its sector argument by 12 and submits the erase to
the SPI helper. The packed writer at `P:0x2677` checks that its
start address is even and pairs the serialized bytes across 24-bit
word boundaries. It supplies an FF byte after a final unpaired byte
when needed. Byte programming through `P:0x270B`, paired programming
through `P:0x26F9`, and erase reach `P:0x259E`. The status loop services `P:0x52EC` and exits on a
status bit; it contains no independent deadline. The shared completion
path `P:0x3A3F` waits for the TX indices to agree, then waits for
`X:0x14DF` to become nonzero, clears it, and waits for it again. It
delays and calls `P:0x4CBB`, which clears the CPU stack registers and
jumps indirectly through the high address loaded at `P:0x4CE0`.
These waits have no explicit timeout. Flash-loop MIDI responsiveness
and a restart after a hardware failure are unverified.

## Relay state and unsolicited output

The external `2A` handler and the relay state machine use separate
fields. The session flag `X:0x14CA` gates three output helpers. A
transition to 1 sets `Y:0x0862`, which permits the non-07 relay path
at `P:0x31FE`. That parser branch sets `Y:0x0DAB` and calls
`P:0x2F8C`. The helper uses `Y:0x0860`, `Y:0x0DAB` and
`X:0x14D0` to refresh `Y:0x0DA8–0x0DAC` (four written fields).
`P:0x2FB5` can first send a `52` subcode 5 frame with the current
`Y:0x0860` value if `Y:0x0DAB == 1`. It then updates the state and
calls `P:0x2F5F`, which changes the peripheral or restarts local
handling as needed. `55` separately writes `Y:0x0C8B` from the
received Boolean and emits the identity-style response. The `4C`
branch tests that field before echoing identity.

| Output | Direct firmware evidence |
| --- | --- |
| SysEx `28` | `P:0x18B4` calls `0x380F`, which sends only if the session flag is 1. |
| SysEx `74` | The RX producer at `P:0x5857` advances a 1,024-position ring index. If it catches the consumer index, it sets `X:0x14C4`. The service loop at `P:0x4AE0` sends the notice and clears the flag. |
| SysEx `4D` | The timing-check path at `P:0x1994` computes a quotient from a peripheral-counter delta. At quotient `>= 0x7F` it sets `Y:0x0001` bit 20 and `X:0x146A`. The service loop at `P:0x4AEC` sends the notice and clears the pending flag. |
| Control Change | `0x3819` emits a B-status on the configured channel and two data bytes when the session flag is 1. Direct call sites supply controls `07`, `4F`, `54` and `55`, including the tuning selector on the `54` path. |
| Program Change | `P:0x2E26` calls `0x3966`. That helper tests the session flag, then emits a C-status on the configured channel and one data byte. |

The call-site index enumerates the direct callers of the session and
notice helpers. Indirect calls and messages emitted through other
constructors remain separate evidence.

## Peer DSP acoustic coefficient layout

The main DSP writes each 16-word group to `X:0x37F80` and toggles
the port handshake at `P:0x5222`. The peer acknowledges each group
through the paired port. The first group is decoded into
`Y:0x0010–0x001F`. The second follows the decode loop at
`P:0x0386` without a coefficient store. The third and later groups go
through `P:0x077D`. That helper reverses the order of the even-position
words into the lower half of each range and loads the odd-position
words forward into its upper half after XOR decoding. Stream offsets
below start after the flash selector word.

| Stream word offset | Groups | Destination in peer Y memory | FIR tap count | Multiply-accumulate loop |
| ---: | ---: | --- | ---: | --- |
| 32 | 64 | `0x0800–0x0BFF` | 1,024 | `P:0x0638` |
| 1,056 | 256 | `0x0C00–0x1BFF` | 4,096 | `P:0x0675` |
| 5,152 | 64 | `0x1C00–0x1FFF` | 1,024 | `P:0x06B4` |

The two header groups and the three FIR ranges account for all 386
groups from the main sender. Each FIR loop combines a Y-space coefficient
with X-space history, performs a right shift of five on its accumulator,
rounds, and stores a result. The loops process 16, 8 and 2 results
respectively per local batch. The resulting rates in hertz and the
roles of the first two groups remain unverified.

The [peer layout index](../../research/jtv-223-peer-layout.json) is reproduced
by checking the decoded count, destination and MAC-loop operands in both
programs.

```sh
python3 scripts/map_jtv_peer.py /path/to/TylerVariax_2.23.vxf \
  --decoder /path/to/dsp56300-disasm --check research/jtv-223-peer-layout.json
```

## Product applicability and variant data

The archive uses one product key, `0x00070005`. The local macOS Line 6
Monkey 1.78 hardware catalog names this key Tyler Variax. The device
label routine at `0x4CC66` and the device panel at `0x1A13C` both
refine the same key with a separate subtype:

| Guitar | Static product grouping |
| --- | --- |
| James Tyler Variax | Same family key. Workbench HD labels subtype 1 JTV-69, subtype 2 JTV-89, and subtype 4 JTV-89F. Its remaining-subtype fallback displays JTV-59, so that label alone does not distinguish 0 and 3. |
| Variax Standard | Same family key, subtype 5. The update dialog at `0x15012` has a Standard-specific older-image rejection with a stated minimum of 2.2. |
| Shuriken Variax SR270 | Same family key, subtype 6. |
| Shuriken Variax SR250 | Same family key, subtype 7. |

The firmware separately selects the Shuriken-style bank and tuning
directories for internal configuration values 6 and 7. Its
`P:0x1579–0x1599` path selects distinct 30-word coefficient sets for
values 5, 6 and 7. It shares one set across values 2 and 4. Workbench HD
also groups 2 and 4 for its JTV-89 tuning names, and 6 and 7 for its
Shuriken tuning names. These branches confirm variant data inside the
shared archive. The packed `89` programs sit outside the standard
60-slot stride. Their use on the JTV-89 and JTV-89F is consistent with
their names and those subtype branches. Their runtime selection or
installer mapping remains unverified. The complete updater policy
remains open.

The Monkey evidence comes from the macOS Mach-O with SHA-256
`47417308c9697456eeed59720ec97281ec226139c707347e4cad3ce787491a37`
and its bundled `Contents/Resources/default.cfg`. The host offsets
above refer to its x86 image. The executable and its decompilation
remain local.

The Workbench HD 2.15 device-label comparison uses the macOS Mach-O
at `0x10003B7AE` and the Windows executable at `0x420090`. Both
apply the same subtype table under product key `0x00070005`.
The macOS image with SHA-256
`531bbcf1a187afe4243c9e48af491acb64841f3986383bb099c69fd9a0be1fe8`
also selects the variant tuning names at `0x10000D728`. The sender-to-handler match follows below.

## Workbench HD 2.15 messages against Tyler 2.23

The H numbers and question numbers below follow the
[Workbench HD inventory at 49a0e9a9](https://github.com/guirossibrum/VariaxWorkbench/blob/49a0e9a9/docs/workbench-hd-inventory.md).
Host addresses refer to the macOS Mach-O identified above. Firmware
addresses refer to the type-0 DSP program. The match is static. Routing
through a POD HD or Helix, physical model configuration, and replies on
actual hardware need separate evidence.

### Connection, identity and MIDI

**Q1.** The host's `L6Version::SetVersionNum` at `0x100061560` packs
`major << 24 | minor_tens << 20 | minor_ones << 16 | build << 8 | suffix`.
The suffix is a lowercase ASCII letter or zero. The text parser at
`0x100061190` separates the two minor digits. The two floors decode as
1.99p and 2.00j, with build zero. Revision 2.23 with no build or suffix
packs to `0x02230000`, above both floors. The firmware's initialized
identity revision at `Y:0x1101` is the four ASCII digits `0223`.
The universal reply at `P:0x37AD` and Line 6 reply at `P:0x378D`
both copy those four positions. The localized POD HD requirement
“2.01” and the exact compare at 2.00j describe the same host gate
at different precision.

**Q2.** The host sends `18 00 00` and waits through
`JTVDetectCallback` (`0x100013D92`). `P:0x323F` consumes both
operands, checks F7 and, for selector 0, returns the live `Y:0x0757`
value as the first byte after the manufacturer header. There is no
separate echoed `18` byte. The host uses that byte directly. Values
1, 2, 4, 5, 6 and 7 display JTV-69, JTV-89, JTV-89F, Standard, SR270
and SR250 respectively. Values 0 and 3 both reach the JTV-59 fallback.
This identifies the effect of each reply value. Which value is stored
on a physical JTV-59, and whether all units carry their expected
configuration, remain unverified.

**Q3.** The manufacturer parser accepts workbench family `07` and
member `05`. Values `00`, `01` and `04` also pass its manufacturer
member filter. The reply helper at `P:0x3830` copies its header from
`Y:0x1105–1109`, initialized with member `05`. The host installs the
detection callback with filter argument `0x7007F`. The model configuration
in the `18` reply is a separate field. `44` has no comparison in 2.23 and therefore no current-buffer
selector there. The `7F` convention does have the claimed meaning in
the 3.10 `44` handler at `P:0x147F2`.

| Host path | Matching 2.23 path |
| --- | --- |
| H01–H02, H23. Detection, selection and Device Info | Identity paths above, then `2A 01` at `P:0x3345` sets the session flag and can schedule a notice. `18 00 00` reads the configuration. Device Info formats cached detection data. Port-name flags, progress events and error fourccs live in the host. |
| H03. Ping | Redetection can use the identity path. The opened ping function builds no separate guitar SysEx command. |
| H04. Sleep | `SleepMode` at `0x10001308A` closes or opens the host MIDI ports. There is no sleep command in that function. |
| H05. Program selection | A channel-matched MIDI Program Change reaches `P:0x3105`. Outgoing program notices use `P:0x3966`. The host chooses `C0` or `CF` and its own 500 ms settle interval. Delivery and any channel translation by an intermediate device remain unverified. |
| H06. Tone follow | Firmware local tone changes and `4E` can reach the session-gated Control Change sender `P:0x3819` with controller `4F`. The host's Helix branch filters for `BF` and `CF`. The outgoing saved tone position is SysEx `37` through `P:0x3385` as detailed below. |

A direct USB Interface send uses the host's one-shot branch. The `POD HD`
and `Helix` flags let `SendMIDI` slice long SysEx at 512 bytes with
5 ms after successful slices and a 2,000 ms timeout per send. These
are host transport boundaries. The firmware parser consumes a byte
stream.

### Program reads, edits and stores

**Q4.** Both full builders (`0x100014138`, `0x1000143E6`) emit
`43`, a six-nibble count of 1,092, a six-nibble zero offset, 6,552
program nibbles, and F7. The 6,572-byte total includes the manufacturer
header. `ToSysEx` at `0x100021584` serializes the updated
`VariaxPatchStruct`. The 2.23 handler at `P:0x340E` consumes both
words, applies the count at `Y:0x1117 + offset`, recalculates the
working checksum and calls the apply helper on F7, then sends `71`.
For a bad terminator it replies `66` after the RAM writes. The
[3.10 full handler](firmware-variax-dispatch.md#0x43-at-p0x14668)
uses the same opcode and nibble word encoding, but takes a count
followed immediately by words, starting at its fixed RAM base. Its
checksum and reply paths also differ. These full write formats are
incompatible. The old HD `44` request and callback's 6,561-byte
`45` reply match the [3.10 read framing](firmware-variax-dispatch.md#read-of-one-stored-slot-0x44).
The 2.23 dispatch has no `44` handler or matching `45` reply.

**Q5.** At or above `0x0200006A`, both ordinary read builders use
four 21-byte `21` messages. Each sends a program byte, two six-nibble
words for inclusive byte offsets, and F7. A host program word is 24
bits (three stored bytes and six reconstructed nibbles). Each
`0x111`-word window is 819 bytes. The four ranges are 0–818,
819–1637, 1638–2456 and 2457–3275. `P:0x3329` calls `P:0x399D`,
which clamps each endpoint to 3,275 and echoes the program, endpoints,
and extent 3,276 before the data. `P:0x39E8` streams seven low
seven-bit values followed by a byte holding the high bits in bit
positions 6 through 0. It pads the final group if needed. Each
819-byte response has 936 data bytes and 27 framing/metadata bytes.
`SysExCallback` (`0x100013676`) unpacks from frame offset 26
and appends each recovered byte low nibble first to the `0x1998`
program buffer. Opcode `0x21` is a stored-slot flash read. The host
query is the 21-byte message above. It names an 819-byte payload.
The framed guitar-to-host reply for that payload is 936 packed bytes
plus 27 frame bytes, 963 bytes in all. Those 963 bytes are the reply,
not the query. HD's workflow default is four such queries. A shorter
payload is a candidate only where a measured framed-reply cap is below
963 bytes. An unknown limit stays unknown. The per-host table is in
[the reply-route note](variax-reply-route.md)
([#540](https://github.com/guirossibrum/VariaxWorkbench/issues/540)).

Workbench HD hardcodes program `0x7F` for the request it labels as the
edit buffer. `P:0x399D` uses the same flash helper `P:0x2914` for this
selector, forming `0x040000 + (0x7F << 12) = 0x0BF000`. Selector
`0x7F` does not demonstrate a working-buffer read. There is no observed
RAM branch. The firmware reads working RAM through `3C`, which the
examined HD read builders do not use. The
[handler run](jtv-handler-emulation.md) reads flash at `0x0BF000` for
selector `0x7F` and returns the planted bytes. A physical read of that
selector is still an owner check.

**Q8.** `61` at `P:0x35AF` recalculates the working checksum, erases
the selected slot sector through its store helper, and programs 1,092
words when the slot is below 60 and the trailer is F7. `71` is an
acknowledgement even when these guards reject the store. The HD state
machine at `0x100015ADC` waits 5,000 ms after sending `61`. Its
`GetPresetChecksum` at `0x100015846` sends `21` for the stored
program's last three bytes, offsets `0xCC9–0xCCB`, at the same
version floor. The host callback recognizes a three-byte `21`
response as a little-endian checksum and signals a separate event.
The [handler run](jtv-handler-emulation.md) returns those three flash
bytes in address order, which is the little-endian order of the
checksum word stored with the slot.
This is a stored-slot readback of one word. The firmware's separate
`2D` opcode compares the saved working checksum with a recomputation
and replies `2D 71` or `2D 66`. No HD builder examined uses `2D`.
The host callback treats an eight-byte `66` in transfer kinds 0, 1 or
5 as error `0x80007104`. The same callback treats `71` as success.
The firmware sends a bare `66` on a bad trailer for `43`, `7B` or
the recognized `7F` paths. A bare `66` and the second byte of a
`2D` reply are separate cases.

| Host path | Matching 2.23 path |
| --- | --- |
| H08. Send edit buffer | Queues the full `43` as transfer kind 0. There is no store in that builder. |
| H09. Request edit buffer | Version split `44 7F`, or four 21-byte `21` queries with selector `7F`. Each query names an 819-byte payload. The framed reply is 963 bytes, guitar to host. The host labels selector `7F` as the edit buffer. On 2.23 that selector is a stored-slot flash read and does not demonstrate a working-buffer read. See Q5. |
| H10–H11. Download selected or all | `SyncPresets` (`0x10000D1DC`) calls the version-selected `RequestPreset` per requested bank/slot. Its second flag supplies a local `SYST` checksum, if readable. For transfer kind 2 with a nonzero checksum, the host can skip downloading a matching program after the three-byte `21` read. |
| H12–H13. Upload selected or all | Upload transfer kind 1 sends full `43`, then at completed progress sends `61` and reads the checksum as above. The upload-all backup is a separate host operation. |
| H14. Progress and errors | The host reports its own events and fourccs. Actual transfer replies and waits are listed above. Cancel calls `AbortTransfers` (`0x100012E70`), sets a host abort flag and waits up to 10 seconds. The transfer loop checks that flag as it drains entries. There is no Cancel opcode and no firmware rollback evidence. |
| H20. Clipboard, revert, undo, redo and selection | Copy and Select All are host operations in the inspected paths. Paste calls `SetPreset` (`0x10000A7E0`), which updates the local bundle and calls `SendEditBuffer` when the slot index matches the selected index and the guitar is connected. That branch does not compare the bank index. `RevertPreset` (`0x10000BCFE`) also contains a conditional full-buffer send. Undo and redo delegate to `ApplyUndoRedoEdit` (`0x10000BF78`), which reapplies the relevant parameter, name, tuning or Pitch FX change through the editor setters. |
| H25. Extract all models | `OnExtractAllModels` calls `ExtractAllModels` (`0x10000E268`), which calls `RequestPresetForModels` (`0x100014F02`). This always queues a nine-byte `44` for `bank * 5 + slot`, with no version split. No counterpart is present in 2.23. Menu reachability remains unverified. |

### Controls, tunings and asset names

The computed opcode in `SendParam` (`0x100013E2A`) comes from
`ParamToSysEx` (`0x1000217C4`), except for the full-buffer body
change and the Pitch FX preload. These are the branches used by
H07 and H17. Full or partial `43` messages share one 2.23 handler.

| Host edit or builder | Message selected | Matching 2.23 path |
| --- | --- | --- |
| BODY index 0 | Full `43` through `SendEditBuffer` | `P:0x340E`, full working buffer |
| Pickup model, PUP1–PUP3 index 0 | `7F`, subtype 0–2, 31 words after the subtype | `P:0x36D0`, selected pickup's model fields |
| Pickup switch or BODY indices 1–4, 7 and 8 | `7F`, subtype 3, 12 words | `P:0x36D0`, body electronics |
| Pickup position or angle | `7F`, subtype 4, 12 words | `P:0x36D0`, pickup placement |
| Pickup index 4 and other generic addressed edits | `43`, one or two words at the parameter definition's offset | `P:0x340E`; `GenerateGenericParamSysEx` (`0x100021FF4`) supplies count and offset |
| BODY indices 5 and 6, tone position and save state | `37`, one nibble-coded word when the builder emits it. Saved position is rounded on a 0–255 scale, and disabling the save uses `0x1FF`. | `P:0x3385` updates `Y:0x113B` and `X:0x150B` |
| BODY index 9, preset volume | `7F`, subtype 8, one word | `P:0x36D0` writes `Y:0x1482` |
| BODY index 10, magnetic blend | `14`, two complementary fractional words | `P:0x3232` writes `Y:0x1541–1542` |
| `SendStringLevels` (`0x100014734`) and `STRG` preset edits | `7F`, subtype 5, six words | `P:0x36D0` writes `Y:0x153A`. This is the preset-level path. |
| `SendAltTunings` (`0x100014574`) and six `ALTT` preset offsets | `43`, six words at offset `0x41C` | `P:0x340E` writes `Y:0x1533–1538`. The separate knob-slot dialog uses the Q7 commands. |
| `SendPitchFXPitch` (`0x100014876`) | `43`, six words at offset `0x2A8` | `P:0x340E` writes `Y:0x13BF–13C4` |
| `SendPitchFXMix` (`0x100014A36`) and `PIFX` indices 7–12 | `43`, 12 words at offset `0x2F0` | `P:0x340E` writes `Y:0x1407–1412` |
| Positive `PIFX` index 0, Pitch FX enable | Preload `43`, 78 words at offset `0x2AE`, then the generic `43` parameter message | Both go to `P:0x340E`. The host waits 500 ms after sending the preload. |

**Q6 / H15.** The global dialog's update and Cancel restore both
send `54`, 44 frame bytes with six 24-bit gains, each low-nibble
first. The host converts dB to gain with `10^(dB/20)`, clamps it at
unity and rounds with a scale of 8,388,607. If the encoded word is
zero it substitutes `0F 0F 0F 0F 0F 07`. The firmware's ordinary
nibble decoder interprets this as `0x7FFFFF`, the positive full-scale
gain, and stores it literally. The 8-byte `57` read returns the same
36 nibbles in a 44-byte frame. The host maps all-zero data to its
0 dB display fallback and bounds the converted display to −18 through
0 dB, using 0 dB for values outside that interval. The 8-byte `56`
stores settings. The 2.23 handler consumes one byte and calls its shared
152-word persistence routine, then sends `71`. The
[3.10 handlers](firmware-variax-dispatch.md#string-levels-0x54-0x56-and-0x57)
have the same three opcodes and six-word nibble framing. Its store
checks F7 and updates only six words. The HD zero substitution is a
host policy and no corresponding 1.75 policy is established here.

**Q7 / H16 and H18.** The knob tuning request `1B` and send `3D`
use selector `(ui_index + 1) & 0x7F`, with the host list skipping the
model position. At `P:0x32C3`, `1B` returns that selector and
12 words: six signed semitone offsets, then six name words holding
18 characters. The reply is 81 bytes. The host copies the 72
nibble bytes from frame offset 8. `WB2AltTuning::ToSysEx`
(`0x100008090`) emits the same order for the 81-byte `3D` write.
`P:0x33BD` updates both live and persisted tuning data, emits a
standalone F7, stores settings, then replies with an eight-byte
`3D` frame. The host accepts that `3D` frame for transfer kind 3.
The loaded tuning directories use fractional semitones on a
`12 / 2^23` scale. The classic profile covers values 1, 3 and 5.
The middle profile includes JTV-89/89F values 2 and 4. The third
covers both Shurikens, values 6 and 7. The loaded profile names and
offsets are in the program index. Individual tuning-dialog button
bindings remain host-side evidence.

**Q9.** The dispatch includes `3C` (`P:0x3393`, a counted
working-RAM window), `4C` (`P:0x344B`, a one-byte state update
and a conditional identity-style reply), and `6D`
(`P:0x360F`, bank name). `3B` and `6C` are absent.
The inspected HD builders use none of these five opcodes. The
3.10 DSP-bypass meaning for `4C` remains unverified for 2.23.

**Q10 / H24.** The [asset index](../../research/jtv-223-host-assets.json)
joins all 58 names from Workbench HD's local `WB2Base.ast` to the
60 paired host and firmware factory programs. It verifies a firmware
table code for 23 of 24 body names and 32 of 34 pickup names. Neutral
Body, 89 Neck and 89 Bridge are present in the host catalog but have
no direct association in those factory pairs. The five packed `89`
programs have zero in the ordinary body and pickup metadata positions,
so their names alone cannot identify the two pickup codes. The edit
branches examined here consume model coefficient blocks. They expose
no per-Standard or per-Shuriken list of legal AST names. The 55
matches establish presence in shared-image factory data. Exact
per-unit availability and the remaining three associations remain open.
The HD `EMDB`, `EMDP` and `ESLG` fourccs are host error
messages, with no like-named status in the firmware. The global
string-level read uses the `57` callback path above. The editor widget handler at
`0x100037104` posts the body/pickup error when its parameter setter
returns `0x80000009`, using the group ID to choose the message.

Reproduce the asset join using the private files:

```sh
python3 scripts/map_jtv_factory_crosscheck.py /path/to/TylerVariax_2.23.vxf \
  /path/to/FactoryPresets.bun --assets /path/to/WB2Base.ast \
  --check research/jtv-223-host-assets.json
```

**Q11.** `61` accepts stored indices 0 through 59, matching the
host's 12 by 5 arrangement. For the name-only `6D` reply, the
firmware uses the current program rather than taking a bank operand.
It maps program values 5–54 up by 55 at `P:0x54A1`, divides by
five, then uses the quotient in a `maci #3` at `P:0x3887` to
form a pointer into the `Y:0x0D23` directory. The reply reads six
words at that pointer as 18 bytes. The exact pointer arithmetic
still needs measurement on the DSP. The program load path maps the
extended display indices back to physical slots at `P:0x54AC`. Values 6 and 7
select the Shuriken directory on the bank initialization path. The
two 22-name directories and the 60 stored slots therefore use
distinct indices.

**Q12.** The Helix port-name questions belong to the host inventory.
The 2.23 image has no model-specific host port name evidence.

H19 preset open calls `LoadPresetFile` (`0x10003A19E`) and then
`SetPreset`, so it can take the same conditional `43` send as paste.
The opened bank and bundle loaders update host data. Save and
recent-list management have no direct DSP opcode. H21–H22 Help,
About and Preferences are host paths. H26 startup loads the two
bundles and the user tuning file. Shutdown can save the last-guitar
bundle and user tunings. H27 builds a dated backup filename. Any
device download for the library is accounted for in H10–H11.
