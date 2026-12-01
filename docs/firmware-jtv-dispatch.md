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
| 2 | `0x13FF0` | `0x1E000` | Exact byte range verified, load mapping pending |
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
the type-0 checksum. Checksums or validation rules for the other regions
remain unverified. The loader shape supports the DSP56300-compatible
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
