# Rust preset-file support and compatibility checks

## Implemented behavior

`src/families/variax/file/preset.rs` reads individual Workbench `FORM/L6PA` files, including the
electric and acoustic default `.vwm` presets extracted from Workbench 1.75.
A separate `src/families/variax/file/bundle.rs` reader supports big-endian `L6BA` banks and `L6CO`
collections, preset extraction, and lossless embedded-preset replacement.
Little-endian variants and other FORM types remain unsupported. These file operations do not contact the guitar. Separate offline coefficient rendering is documented in [host pipeline](../research/host-pipeline.md).

The reader validates file/container lengths and the required information chunks,
then exposes the preset name, device ID/version, model slots/IDs, enabled flags,
ordinals, parameter types, and raw value bits. Unknown chunks and untouched bytes
remain in the original buffer. It preserves nonzero odd-chunk padding and does
not reorder models, parameters, or metadata. Ambiguous duplicate required chunks,
model slots, or parameter IDs are rejected rather than silently edited.

`rename` replaces only the fixed 32-code-unit UTF-16BE name field. Names exceeding
that capacity, containing NUL, or splitting surrogate pairs are not written.
`set` modifies only the four stored value bytes of an existing parameter, retaining
its integer/float type. Parameter editing is limited to legacy electric Variax
device IDs `0x00070000` and `0x00070004`; explicit edits enforce the recovered
[parameter domains and original UI body restrictions](parameter-domains.md).
Imported unknown/out-of-domain fields remain lossless until explicitly edited. There is no device transmission.

A PINF target of `0x0003000A` is a PODxt Live tone, not a Variax preset. The
guitar editor does not open or rename it. That librarian is documented in
[POD presets](pod-presets.md).

CLI commands:

```sh
cargo run -- inspect INPUT.vwm
cargo run -- roundtrip INPUT.vwm COPY.vwm
cargo run -- rename INPUT.vwm RENAMED.vwm "My Guitar"
cargo run -- set INPUT.vwm EDITED.vwm 02010001 200000 float 2.5
```

Output files are written to a temporary sibling, synced, and atomically persisted
without replacing existing paths. Existing paths are refused. The
parameter command uses hexadecimal **file-local** slot/parameter IDs, which differ
from MIDI metadata IDs. Example slot `02010001` / parameter `200000` denotes
pickup 1 position. Its stored numeric units are preserved.

## Recovered file layout

Derived from the original bytecode/CFR output:

| Container or chunk | Meaning |
| --- | --- |
| `FORM L6PA` | Individual preset; 32-bit big-endian chunk lengths |
| `PINF` | Format version (1), target MIDI product ID, 32 UTF-16BE name units, device version |
| `LIST PATC` | Model collection |
| `LIST MODL` | One model instance |
| `MINF` | 32-bit model ID, 32-bit slot, ordinal byte, two reserved bytes, enabled byte |
| `PARM` | 32-bit parameter marker/ID, type, raw value bits; effective ID is low 24 bits |
| Other chunks | Preserved without reinterpretation |

The original format reader uses word alignment, and parameters use type 0 for
integers/booleans and type 1 for IEEE-754 float32 bits. The Rust reader keeps unknown
value types as raw data and refuses to edit them.

Source references, relative to `analysis/decompiled/mac/`:
`cmn/l6java/io/iff/L6IFFParser.java`, `L6IFFUtils.java`,
`cmn/l6java/patch/L6Patch.java`, `L6Model.java`, `L6ModelParam.java`.

## Verification against the original application code

`scripts/InspectPreset.java` loads files using Workbench's own
`L6PatchUtils.LoadPatch` and can reserialize them using `L6IFFUtils.SaveFile`.
It runs headless from the original JAR with no editor UI or hardware connection.

`python scripts/verify_preset_compatibility.py` runs six checks:

1. Electric default: Rust and Java summaries agree; Rust roundtrip is byte-identical.
2. Acoustic default: same comparison and preservation checks.
3. Java reads the Rust-renamed preset, including an emoji encoded as a surrogate pair.
4. Java reads a Rust pickup-position edit with the expected float bits.
5. Java re-saves that edited preset, and Rust reads the same models/parameters back.
6. Attempting to overwrite an existing output fails and preserves its bytes.

All six passed. The report is `analysis/reports/preset-compatibility.json`.
The initial electric reference summaries are `default-preset-java.txt` and
`default-preset-rust.txt`; their contents match exactly.

Rust unit tests additionally exercise unknown chunk/padding preservation,
type mismatches, nonexistent parameters, Unicode bounds, every truncated prefix,
and corrupted lengths. These checks establish compatibility for the tested
files and edits; they do not establish that arbitrary models are valid on hardware.

## Electric Variax 500/700 prerequisites

[#549](https://github.com/guirossibrum/VariaxWorkbench/issues/549) covers
both electric models. Central maps them to the shared MIDI product
`0x00070000` and lists family firmware 3.05 and 3.10. The reply cannot
distinguish the instruments. Installed firmware, exact identity replies and
native routes still need evidence attributable to each model. Central lists
Acoustic (`0x00070001`), Bass (`0x00070002`), Tyler (`0x00070005`) and
Bass 705 (`0x00070006`) separately. [Firmware provenance](../research/artifact-provenance.md).

Two synthetic L6PA presets were compared with their PINF targets set to
`0x00070004` and `0x00070000`. Rust and the original Workbench 1.75 Java
reader agreed on all four summaries. Each pair differed only in the target.
Rust tests compare model and parameter fields, byte-preserving reads, and
renames. They also check mixed-target L6BA banks and L6CO collections. The
fixture payloads are identical across
targets by construction. Representative files and reads from each model,
model-data differences and renderer equivalence remain pending. The existing
[full-output oracle](../research/host-pipeline.md) uses the 300/600 target.

The existing [member-zero comparator](linux-transport.md#identity-compare)
is synthetic. The current-settings fake checks that the shared identity
stays unverified and that a wrong-family reply stops the read before its
session starts. A missing metadata block exercises session cleanup and
checked link release. A failed release suppresses a complete synthetic
300/600 snapshot. A synthetic 500/700 full-buffer read uses the
contributor-reported 32-word 0x3C framing, retains only the 873-word factory
prefix, and validates the complete editable image. Tests inject the fake into
the GUI's confirmed read worker and the CLI's parsed action dispatch. The GUI
labels the partial preview; CLI JSON identifies the result kind and valid word
span. Both withhold results after a checked-release failure. These fixtures do
not enable native GUI or CLI device actions for this family.
Luca's observations describe one 500 on macOS with a Variax USB Interface.
Installed firmware and native checked release remain unverified.

The offline [500/700 renderer proxy replay](../../scripts/verify_electric_500_700.py)
retargets twelve settings files derived from the fingerprinted 300/600 3.10
archive to product `0x00070000`. With fresh initialized Workbench 1.75 Java
and emulated native state per input, Rust `host-std-v1` matches all 12 packed
outputs byte for byte (39,312 bytes). This is initialized-host agreement,
not proof of a 500/700 factory program or audio equivalence.

Against the corresponding archived **300/600** factory prefixes (words 0–872),
all 12 differ: 557 words in total, including three coil-gain words and eight
mix-input words. Distances are 531 one-count, 16 two-count, seven three-to-six
counts, and three larger coil-gain differences (two 31,066 and one 76,223).
A selected 12-preset sequential host replay exactly matched the isolated host
prefixes; that order is not the firmware generation order. Luca reported
firmware-order state in unused coil gains and rounded mix inputs as leads, not
established explanations for this sample's residuals. The source preset
metadata omits the original authoring floats' fourth byte. See the
[comparison summary](../../tests/fixtures/electric-500-700-proxy-parity.json)
and [contributor report](https://github.com/guirossibrum/VariaxWorkbench/discussions/547#discussioncomment-20140384).

Input gaps: no independently identified 500/700 factory archive or native
500/700 preset set, no 700 device observations, no full 500 factory load
(the tail can be stale), no original firmware authoring inputs or established
factory generation order, and no authenticated historical Mac math runtime.
Luca's observations cover one 500, not a physical 700. Native route, checked
release, working-buffer audition and stores remain unverified on 500/700.

1. Add the read-only GUI and matching CLI action through the shared family
   path, with unsupported routes identified explicitly.
2. Qualify working-buffer behavior and coefficient parity before adding
   audition. Evaluate stored writes separately against the original store
   flow. Physical checks need separately approved owner or community test
   cards.

## Native DSP packing primitive

`src/dsp.rs` implements the native engine's intermediate `L6VariaxHWPatch::Pack`
routine: 1,091 data words contribute their low 24 bits to an additive checksum;
the routine emits those words plus the checksum as 1,092 big-endian 24-bit words,
3,276 bytes total.

This was verified by executing the **original i386 routine** at `0x1bd10` in
Unicorn 2.1.4 on deterministic synthetic inputs. The harness resolves the code
through Mach-O segment mappings and binds it to REA's target digest and function
extent. Only routine code, private object/output memory, and stack are mapped;
no OS API stubs or hardware interfaces are supplied. Emulation has time and
instruction limits and must return to a sentinel address.

Reproduce with `.tools/python/bin/python scripts/verify_native_pack.py`.
Its source is based on the [official Unicorn Python API tutorial](https://www.unicorn-engine.org/docs/tutorial.html).
The report is `analysis/reports/native-pack-emulation.json`; synthetic input/output
fixtures are in `tests/fixtures/native-pack-*.bin`. `cargo test` compares the Rust
output byte-for-byte to the original machine-code result, including high-bit and
overflow cases. A separate boundary test checks zero and wrapping sums.

The Java layer overlays metadata and applies its own checksum pass afterward.
This primitive is therefore **not a completed uploadable patch generator**.
Body/pickup coefficient calculations, their rounding behavior, and the final
patch assembly remain to be recovered and validated.

## Bank reference checks

`python scripts/verify_bundle_compatibility.py` asks the original Java writer to
create both fixed L6BA and non-fixed L6CO containers with a Unicode bank name.
Both original Java and Rust summaries agree, and Rust extracts a preset with the
same model/parameter summary as the input. Both checks passed. Embedded replacement
has synthetic Rust coverage; exhaustive vendor-bank variants remain unverified.
The GUI now browses and edits existing presets within banks/collections and saves protected whole-container copies; see [bank editing and reference checks](../guides/bank-editor.md).
