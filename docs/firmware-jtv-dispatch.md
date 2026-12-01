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
