# Offline bank and collection editing

The Rust GUI opens individual `.vwm` presets, fixed `.vwb` banks and `.l6c`
collections. The file's big-endian `FORM` content determines its type, not its
extension. L6BA and L6CO roots can contain BANK or FLDR children, as supported by
the original Java reader. Unknown chunks, header bytes, parameter types and
padding remain in the retained byte buffer.

The editor header lists the banks in a dropdown and the selected bank’s presets as numbered slots. The current slot is green, and an exclamation mark identifies a slot that differs from the last saved file. The model name, author and notes follow the selected preset.
Selecting a preset does not dirty the document or clear redo. Edits immediately
replace that preset in the retained container. Undo/redo and grouped gestures
snapshot the entire document and its selection; unrelated presets remain intact.
Switching presets ends an active gesture. Invalid selection, failed parameter
validation and failed replacement leave bytes unchanged.

Save copy writes the **whole container**, with the corresponding `.vwb` or `.l6c`
extension suggested. It uses the existing sibling temporary-file/sync/atomic
non-overwriting persistence path. Existing files are refused, including the
source. Opening another file or quitting uses the whole-container dirty state.
Browsing and edits are disabled during an active operation; physical access
remains locked, and tests use only a fake completion channel.

The editor starts on the first nonempty bank. A collection with one or more
empty folders opens with a selected folder and no selected model. A fixed
library with no models, or a root with no banks or folders, is available to the
file reader but the editor rejects it and keeps the previous document and source.
The Variax editor opens libraries of L6PA models. The file reader can also
inspect and preserve embedded L6FS and L6AS entries.

Unsupported roots, little-endian RIFF/FORM variants, ambiguous/truncated data and
invalid lengths fail without modifying the input. The big-endian Workbench 1.75
files are the verified historical variants; no Workbench HD or POD-bank format
compatibility is inferred. Presets with unknown device IDs remain readable and
copyable; the existing legacy-electric edit guard still applies.

## CLI replacement

```sh
cargo run -- inspect-bundle INPUT.vwb
cargo run -- extract-preset INPUT.vwb PRESET.vwm 1 0
cargo run -- replace-preset INPUT.vwb REPLACEMENT.vwm NEW.vwb 1 0 --confirm
```

Indices are zero-based. Replacement can change preset length. Only the target
preset and its ancestor length fields change; following presets and unknown
chunks retain their bytes. These commands operate on files only.

## Verification and an original-reader limitation

Synthetic Rust tests cover both roots with three banks, five presets and an
empty first bank. They check browsing, edits across banks, whole-document
undo/redo, grouped edits, failed edits/selections, resized replacement, odd
unknown chunks and their nonzero padding, following-preset preservation,
unsupported inputs and atomic save refusal. Expected complete containers are
rebuilt independently from synthetic source data. A headless GUI test uses the bank dropdown and numbered slots for both formats. It checks that author and notes survive selection and reopening a saved copy, that the slot difference follows save and undo/redo, and that a simulated active operation prevents selection changes.

`python scripts/verify_bundle_matrix.py` uses the original Java bundle writer
to create L6BA and L6CO containers with three banks and five synthetic presets.
For each format, it verifies:

- Original Java and Rust read identical bank/preset summaries, including an empty
  bank and UTF-16 bank names.
- Injected even-length unknown chunks at root, bank and preset levels remain
  readable. Rust replacement preserves every unrelated extension.
- A larger replacement preset is read correctly by original Java; all five
  extracted presets have identical Rust/original-Java parameter summaries.
- Java reserialization of the edited container remains readable by Rust with
  the same summary. Java may drop unknown chunks in its own new output; Rust
  does not drop them from the edited source/copy.

**Observed limitation:** injecting word-padded odd-length unknown chunks makes
the original Java reader throw `EOFException` for both roots. Its container loop
increments by declared chunk size plus eight while chunk reading consumes word
padding. That static observation explains the tested failure; it does not prove
every odd-chunk arrangement fails. Rust accepts/preserves the tested odd chunks,
but original-Java compatibility is not claimed for those files. The harness
records the rejection separately from the passing even-extension cases. The
first unsuccessful reference log remains local; no acceptance tolerance was
added.

Reports are non-overwriting, content-addressed
`analysis/reports/bundle-matrix-*.json`, with original JAR, synthetic source,
helper, driver and Rust executable SHA-256 values. The original JAR remains
ignored/local; only file readers/writers run, without editor/native/device APIs.
The GUI bank fixtures contain only the committed synthetic host preset,
synthetic names and artificial unknown chunks. This proves tested file/editor
behavior, not a guitar backup, sound equivalence, hardware recovery or permission
to send a bank to equipment.

## Distinct bank and collection coverage

The #33 baseline uses the existing bank document workflows and the comparable
synthetic `BundleFile` unit cases. It includes the historical bank truncations,
the committed fixtures, embedded FORM parse and replacement, fixed-bank rename
boundaries, and the two-slot collection replacement. Version 1 counts each
format separately by exact source bytes, operation, and options such as bank
and slot, replacement bytes, or destination state. The standalone VWM inventory
covers the shared arbitrary-file smoke sweep. Factory ordering and backup
import are device topology and provenance checks. CLI dispatch and library
transfers have their own workflow suites.

| File type | Baseline | Expanded total |
| --- | ---: | ---: |
| VWB (L6BA) | 264 | 4,390 |
| L6C (L6CO) | 23 | 4,250 |

Fixed layouts without a random seed cover empty banks and folders, mixed bank
and slot counts, unknown chunks and their padding, longer and shorter slot
replacement, text limits, and malformed lengths and bank names. Selection,
failed edits and non-overwriting saves check the selected bank and model,
dirty state, history, and the applicable source and destination bytes.

```sh
cargo test --offline --locked --test integration \
  bank_document::bank_and_collection_matrices_each_expand_fivefold -- --nocapture
```

The bounded reference uses Workbench 1.75's `L6PatchUtils.LoadPatchObject`.
`L6Bundle.AddIFFContainer` recognizes BANK and FLDR, while
`L6PatchBank.AddIFFContainer` reads L6PA, L6FS and L6AS entries.
`L6PatchBank.AddIFFChunk` decodes the fixed UTF-16 BINF name and strips
trailing nulls and spaces. The shipped `L6BundleBrowser.Save` selects the
bundle or collection filter and calls `L6IFFUtils.SaveFile`, whose writer
can replace the destination. The reference test gives that writer a fresh
path. Rust Save Copy has its own atomic non-overwriting contract.

With the local Workbench JDK and JAR variables from the VWM check below, run:

```sh
cargo test --offline --locked --test integration \
  bank_document::bank_and_collection_match_bounded_original_workbench_read_and_save \
  -- --ignored --nocapture
```

Twelve inputs agree on bank and preset summaries before and after original
resave, with bank and embedded file kinds preserved. Six of those resaves
drop injected even-sized opaque chunks. Two additional inputs reproduce the
original's odd-padding EOF, and Rust preserves those inputs. The reference
comparison records reader and serializer behavior. Rust-only tests establish
the preservation, rejected edit and Save Copy expectations.

## Individual legacy VWM file coverage

The #33 matrix applies to individual legacy Variax `FORM/L6PA`, `L6FS` and
`L6AS` synthetic files. Its version 1 baseline has 4,432 distinct parser
inputs: the 333 historical structural truncation and oversized-field cases,
the 4,096 inputs from `tests/integration/malformed.rs` using xorshift64 seed `0x600`, and
three complete synthetic controls. The historical smoke test expects the
parser to return without panicking. The manifest records its current accepted
and rejected counts separately from expected results for the new inputs.

The expanded matrix has 44,170 distinct operations and inputs combined.
It adds 144 expected-success cases and 39,594 expected-rejection cases.
The inputs vary outer lengths, nested headers and declared payload bounds,
fixed model and parameter fields, and extension placement and padding.
Name and metadata cases cover UTF-16 boundaries, ASCII INFO and Unicode UNFO,
malformed text, and preservation of file bytes after rejected edits.
Each case identity consists of its normalized operation (parse, author read or
notes read) and exact bytes. The manifest hashes the sorted identities as an
operation byte, big-endian 64-bit input length and input bytes per case.

```sh
cargo test --offline --locked --test integration \
  vwm_file_coverage::vwm_file_matrix_reaches_fivefold_distinct_inputs -- --nocapture
```

The version 1 baseline digest is
`bb511bfff97cbc85a01ed7ed2f767ebca8b473c115fa9fd84dfeb1292017cd26`.
The expanded total digest is
`6c02d915c75fce9f4a8b19687d96281d060339f4e7f0a329e0031b6624375cf6`.
The command prints counts by case class and measured runtime.

The optional original-reader check uses the local Workbench 1.75 macOS JAR
and its reader only. Set `VARIAX_WORKBENCH_JDK` to the local JDK's `bin`
directory and `VARIAX_WORKBENCH_JAR` to the extracted original JAR.

```sh
cargo test --offline --locked --test integration \
  vwm_file_coverage::vwm_file_matrix_matches_original_read_scope -- --ignored --nocapture
```

Of 24 bounded synthetic files, nine matched exactly on the reported name,
device/version, models, parameters, author and notes. Nine matched after
accounting for the original's filename fallback for an empty stored name.
Rust returns the stored empty name. Six files with the selected odd-padded
unknown model extensions produced `EOFException` in the original and were
preserved byte for byte in Rust. The original container loop counts declared
chunk sizes while the leaf reader consumes word padding. This evidence covers
the selected layouts, and the malformed-input safety expectations come from
the Rust tests.
