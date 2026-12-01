# Tyler Variax 2.23 static audit

This is the firmware side of [#473](https://github.com/guirossibrum/VariaxWorkbench/issues/473)
for James Tyler Variax, Variax Shuriken and Variax Standard. Addresses in the
archive, the DSP's loaded word addresses, and runtime flash addresses are
different coordinate systems. The findings below come from local files.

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
| 1 | `0x31FF0` | `0x40000` | Exact byte range verified, records and load mapping pending |

The three regions cover the chunk exactly. Every `dinf` declares version
2.23. The archive contains one declared product and has no per-model image
directory in the container. Whether the code or data selects a variant
internally, and the host's exact applicability checks for the three guitars,
remain unverified.

Type 0 has 144 records with the same three little-endian 24-bit header
fields as the 3.10 main loader. There are 119 records with tag 0, eight with
tag 1, and 17 with tag 2. The terminator declares entry `0x15B8`, covered by
a tag-0 load. The sum of the little-endian 24-bit words up to and including
the terminator, reduced modulo `2^24`, matches the trailer word
`0x11E452` at byte `0x13E7B`. The next 370 bytes are all FF. This verifies
the type-0 checksum. Type-1 programs and five type-2 sub-blocks also have verified checksums, described below. The loader shape supports the DSP56300-compatible
interpretation, with the exact fitted part still unverified.

The [container index](../research/jtv-223-container.json) lists each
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

The [dispatch index](../research/jtv-223-dispatch.json) reconstructs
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

Type 1 contains 64 consecutive 4,096-byte sectors. Sectors 0–59 hold
3,276-byte named programs followed by FF padding. Each program's first
1,091 little-endian 24-bit words sum modulo `2^24` to the stored
checksum at byte `0xCC9`. Sector 60 begins with another named record
that passes the same check and has a different tail. Sectors 61–63 are
outside this named-record inventory. The 18-byte name at byte `0x9F9`
is stored with bytes reversed within every word. Both the name field and
the 3,276-byte extent match the [3.10 factory format](factory-extraction.md).
That agreement leaves field-by-field compatibility unverified.

The nine groups of five at sectors 10–54 have a common name stem within
each group and descend from suffix 5 to 1. The group at sectors 5–9 also
has that pattern, making ten named groups. Sectors 0–4 duplicate
individual programs elsewhere, and sectors 55–59 include three differently
named programs and two duplicates. These are archive groups; displayed
banks, bank names and model-specific assignments need the host mapping.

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
different absolute calls. That supports a second code segment for the
same ISA. How it is selected and loaded remains unverified. Blocks 1–5 start
with their block number in the high byte of a little-endian word, then
contain 6,176 more words and FF padding. The five equal-length payloads
are table candidates. Their body/pickup assignments and mapping to
processor address spaces remain unverified. The tuning path has a
runtime six-word lookup at `Y:0x07DA + 3 * selector`; its apply routine
at `P:0x54D0` caps the selector at 11 before looking up the values.
This trace identifies the runtime tuning lookup, while its fully
initialized table and names remain to be mapped.

The [program index](../research/jtv-223-programs.json) records the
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
contain the non-padding extent in each record. This is distinct from
the little-endian type-0 and type-1 checksums.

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
