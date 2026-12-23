# PODxt Live tone files

Issue #29 adds an offline librarian for individual PODxt Live tone files and
target-validated bank/collection editing in the Rust core.
It does not edit a connected POD, send MIDI or USB, switch presets, or write
firmware. This document separates historical findings from the later,
source-backed Line6Edit host-scale control subset. Neither those source scales
nor these offline edits establish device-accepted ranges or physical behavior.

## File compatibility matrix (#574)

Nine offline tests cover four synthetic cases: `.l6t`, `.l6c`, a collection
`.vwb`, and a fixed-bank `.vwb`. Each covers editor open/import, Save, Save As,
and HTML export (20 case/action cells), plus binary extraction for bundles.
They preserve unknown chunks and test collisions, 40 protected-source cases,
eight wrong-target mutations and actual synthetic Variax/HD files. The startup
backup offer and verified backup extraction have separate fake/offline tests;
no backup or device I/O is performed by the matrix. The original Java reader
reopens all four edited files and their Save As copies with the same known-field
projection; it is not a byte-preservation oracle. Its
`L6PatchUtils.LoadPatchObject`/`LoadPatch`, `L6BundleBrowser.Save`, and
`L6ToneCompatibilityFilter.GetCompatibility` are the reference operations.
In this oracle Java rejects odd unknown chunks with EOFException while Rust
preserves them. Bass PODxt Live individual tones are translated into untitled
PODxt Live drafts with a warning ([#605](https://github.com/guirossibrum/VariaxWorkbench/issues/605)).
Bass tones selected from `.l6c` and `.vwb` collections open as translated
copies after two optional warnings; the source collection stays unchanged.
The read-only browser and CLI selection cover three synthetic collection and
bank cases ([#608](https://github.com/guirossibrum/VariaxWorkbench/issues/608)).
Line 6 Edit 3.06 `L6TonePatcher.TranslatePatch` repairs older Sharc tones
before Bass-to-guitar substitution. `FixVariaxParams_L6E_Pre_2_10_2` converts
eight linked-guitar controls for Line 6 Edit files older than 2.10.2.
For unknown or Line 6 Edit creators, `FixOldBPxt` moves two Bass parameters
before 2.10, `FixSharcToneReverb_L6E_Pre_2_12_12` swaps reverb values before
2.12.12, and `FixSharcToneNoiseGate_L6E_Pre_2_09_09` repairs the gate before
2.09.09. `GetSetAllParams` then normalizes files before 2.09.18 through the
97 ordered PODxt Live selectors in `L6SharcToneParamMap`; finally the creator
is overwritten with the Line 6 Edit 3.06 defaults. A missing metadata container
inherits current editor defaults; an existing container with missing creator
tags is unknown. These stages run on individual editor imports and selected
collection members ([#606](https://github.com/guirossibrum/VariaxWorkbench/issues/606)).

The map's reads may create missing models and parameters, replace an incorrect
fixed-slot model, or choose the first of two routing slots. Its writes keep value
bits and set the target definition's type, including integer for an absent
definition. Synthetic Java-oracle comparisons cover the complete selector list,
effect layouts, routing, creator/version boundaries, and cross-reader saves;
they do not establish physical device behavior. The reference is the local
Line 6 Edit 3.06 `Line 6 Edit.app/Contents/Resources/Java/Line6Edit.jar`.
Serializer differences, projection-equal: Java generates a current-time IDAT
and amp name, emits a shorter PINF, and may reorder model records; Rust retains
unknown fields, extended PINF bytes, and its existing model order.

An original X3 file fixture has not been established.
The bundle-browser Save, Save As, close and focus rows are covered by the
GUI and session CLI tests in [#611](https://github.com/guirossibrum/VariaxWorkbench/issues/611),
including failed-save retention and unchanged external data.
The librarian splice test adds 23 save-and-reopen cells across `.l6c` and
`.vwb` collections and a synthetic fixed-bank `.vwb`. It checks full member
bytes and the opaque bundle chunk after duplicate, remove, reorder, and folder
add, rename, move and delete, including fixed-bank reorder and unlock. It also
checks three locked membership refusals and nine mixed-target bundle refusals.
The Rust splice checks follow the whole-span behavior described below. The
original Java reader also reopens 23 CLI librarian outputs from separate
three-bank fixtures. It verifies bundle type, folder and preset order, names,
counts and PODxt Live target IDs for seven operations per collection extension
and nine for fixed-bank `.vwb`, including reorder and unlock. Librarian prompts and action order
are tracked by [#573](https://github.com/guirossibrum/VariaxWorkbench/issues/573).

## Bundle browser save and close (#611)

Line 6 Edit 3.06 saves a named browser to its current file and opens a file
chooser for Save As or an unnamed browser. A newly opened, unchanged browser
is clean even if unnamed. Closing a modified browser offers Cancel, No and Yes; Yes closes only after a successful save. The first browser
is attached to the librarian; additional browsers detach, and reopening the
same source raises its existing browser. The GUI and session CLI support these
flows, with atomic editor Save and non-overwriting Save As.

The Windows and macOS 3.06 decompiled trees contain a `settarget` handler that
sets all patch IDs to PODxt, but the browser installs no action binding and no
other class issues the command or calls the bundle method. It is present but
unreachable in 3.06 and is not offered by this app. It does not translate model
parameters or present a target list.

## What was recovered

The original Workbench common code stores a Sharc tone with the same IFF patch
class used for other FORM tones. Local sources, kept out of git:

- `analysis/decompiled/mac/cmn/l6java/patch/L6ToneFileIFFMap.java` maps
  `FORM/L6PA` to `L6Patch` type 0, `FORM/L6FS` to type 1, and `FORM/L6AS` to
  type 2. `L6TE`, `L6BA`, `L6CO`, `L6GP`, and SoundDiver containers are not
  individual tones. `L6PatchBank.AddIFFContainer` accepts L6PA/L6FS/L6AS patch
  entries in a bank. Rust admits the three individual types in its bank reader;
  this is static format evidence, not a vendor save oracle.
- `analysis/decompiled/mac/cmn/l6java/device/L6ProductConstants.java` sets
  `PODXT_LIVE` to 196618 (`0x0003000A`). `IsVariaxFamily` is the high word
  `0x00070000`. Other Sharc product ids, including Bass PODxt Live 196619,
  are not this target.
- `analysis/decompiled/mac/cmn/l6java/patch/L6Patch.java` method
  `UpdateMetaAmpName` reads model slot 196608 (`0x00030000`) for a Sharc tone.
  `UpdateMetaNotesForSetup` reads slot 196609 (`0x00030001`) only when
  `GetType()` is 2. That is the L6AS container. The stored model id is passed
  to `L6Assets.GetAssetName`. For device 196618 that call skips the debug
  table, the Vetta arm, and the bass-only arm. The mac and Windows copies
  return the same 348 names on the remaining path, including later
  fall-through switches. An id that path does not return stays raw. The
  fallback phrase "Unknown model" is not stored as a name.
- `analysis/decompiled/mac/cmn/l6java/patch/L6Model.java` reads a MINF as
  model id, slot id, ordinal, two ignored bytes, and an enabled byte.
  `L6Buffer.Read8` returns a Java signed byte (`(byte)(get() & 0xFF)`,
  mac and Windows lines 345–349). That byte is stored in `int m_ordinal`,
  so `0x80` is -128 and `0xFF` is -1. Enabled is `Read8() > 0`, so those
  same bytes are disabled. The Windows `L6Model.AddIFFChunk` copy matches
  the mac lines 212–215. A chunk shorter than 12 bytes keeps the model and
  slot only. The file bytes, including the two ignored bytes and any bytes
  after the first 12, stay as stored. The enabled byte is not a bypass
  flag, and this librarian does not write it.
- `analysis/decompiled/mac/cmn/l6java/patch/L6ModelParam.java` reads a PARM
  as three 32-bit words: the low 24 bits of the first word are the id, the
  second word is the value type (0 int, 1 float), and the third word is the
  raw value. The stored high byte is kept and is not required to be `0x3F`.
  Any other length stays opaque. This Workbench-source audit did not find
  PODxt knob definitions in the inspected `L6ParamDefinition` classes; those
  classes construct definitions for Variax and Variax Acoustic. That bounded
  negative does not describe the separate Line6Edit source summarized below.
- `analysis/decompiled/mac/cmn/l6java/midi/L6MIDIJava/L6MIDIJava.java` defines
  `L6HW_ID_PODXTLIVE` as 18000. That MIDI hardware id is not the PINF target.

The PINF layout used here is the shared Workbench layout already accepted for
guitar files: version word 1, target id, 32 UTF-16BE name units, then the
device-version word. The device-version word is preserved. It is not required
to be the archived firmware catalog value `0x03010000`. Bytes outside the name
field, including unknown chunks, odd-length padding, short PARM chunks, and
the PINF tail, are kept. Duplicate model slots are rejected because
`GetModel(slot)` would be ambiguous.

Vetta slots `0x01030000` and `0x01040000` are not used. Guitar slots
`0x02010000` through `0x02010005` are not applied to a POD tone.

## PODxt Live parameter-domain audit (#572)

The listed operations are offline, target PODxt Live, and edit only supported
existing records. “Partial” means broader model-specific records, noncanonical
inputs, or other host behavior remain unresolved; it is not a hardware claim.
The generic editor selectors use the remembered pack mask. Companion values
after model changes await the firmware companion catalogue. The editor preserves
matching controls and marks other neutral fallback values as unknown; those
fallbacks are not verified firmware defaults.
For PODxt, `L6SharcToneParamMap.GetModelForGroup` and
`GetModelParamForGroup` request creation of missing models and parameters;
`GetSingleSlotModel` / `GetDualSlotModel` use the unset model ID for an absent
amp, cabinet or effect, and `L6Model.FindParam` creates a zero-valued record.
The offline editor creates missing records on an explicit edit, and also
initializes the source-verified controls on single-tone open as described below,
preserving the unset model ID until model selection. Opaque or ambiguous records remain
uneditable. In an offline PODxt Live editor, absent models use the source's
model ID, enable and slot values, and a missing parameter is displayed as the
zero value created by `L6Model.FindParam` and marked “Not stored”; CLI
`controls` reports the same value and its storage state.
Opening one offline Live tone applies the 83 registered selector reads to its
in-memory patch. Missing models and integer-zero records are created without
marking the document dirty or writing the source file. A later editor save
serializes those records; stateless CLI edit applies the same reads before
saving its copy. Bundle and live-editor selections remain open.
An explicit edit retypes a source-created integer-zero float control.

### Original PODxt Live control registration (#572)

In Line 6 Edit 3.06, `L6SharcToneEditor` selects the XT and Live branches for
the PODxt Live, with Bass, Pro and Flex/HD147 branches false. Its `OnInit`
registers the enabled block toggles and routing controls first, then
`SetupAllPanels` calls Amp/Cab, Mic, Comp/Gate, Stomp, Mod, Delay, Reverb,
EQ and Bottom setup in that order. `L6EditorGUIBase.CreateKnob`, `CreateCombo`
and `CreateParamLabel` register controls with `L6ParamRouter.AddControl`;
multiple widgets for one selector become peers, leaving one map key. The
following are the 83 distinct selector IDs in first-registration order for
those branches (hexadecimal):

- Block toggles and routes: `40070002 400b0001 40030006 40010001 40060002 40090000 40040009 40050009 40080006 20050008 20040008 20080005 200a0001`.
- Amp/Cab: `000c0004 000c0005 0005000a 000c0007 00010002 00010003 00010004 00010005 00010006 00010007 10010000 10020000`.
- Mic, Comp/Gate: `000d0000 00020001 00060001 00060000 00070000 00070001`.
- Stomp: `00030001 00030002 00030003 00030004 00030005 10030000`.
- Mod: `00040001 00040002 00040003 00040004 00040005 00040007 10040000`.
- Delay: `00050001 00050002 00050003 00050004 00050005 00050007 10050000`.
- Reverb: `00080002 00080001 00080003 00080004 10080000`.
- EQ: `00090001 00090002 00090003 00090004 00090005 00090006 00090007 00090008`.
- Bottom: `000c0009 000c000b 000c000e 000c0012 000c0014 000c000a 000c000c 000c000d 000c000f 000c0010 000c0011 000c0013 000c0015 000a0000 000b0000 100b0002 000c0000 000c0003 000c0001`.

`L6Editor._UpdateAllControls` invokes `L6ParamRouter.UpdateControlsFromPatch`.
For each key in the router's `HashMap.keySet()` iteration, the router asks
`GetParamDefinition`, then `GetParam`, then updates the control. The map is a
`HashMap`, so registration order is **not** an iteration-order guarantee; the
original runtime and map state must be matched before using an observed order
as a byte-serialization contract. The two getters both reach `GetParam`, which
uses `GetModelForGroup` and `GetModelParamForGroup`. `L6Model.FindParam` adds a
missing integer-zero record. After the router pass, initialized editors call
`L6SharcToneEditor.OnUpdateAll`, which also reads controls while updating the
room overlay, EQ graph, block routing, amp and Variax panels and Tweak list.
`OnInit` calls `UpdateBlockToggles` before panel setup as well. A synthetic
empty-tone comparison calls both getters for all 83 selectors and uses Line 6
Edit 3.06 `L6IFFUtils.SaveFile`: all 76 resulting `MINF` and integer-zero
`PARM` chunks match the Rust output as a multiset. A representative 46
post-router room, EQ, overlay, routing, amp and Tweak reads added no chunks
after that router pass. This does not cover every model-dependent path. Whole-file bytes were not compared: `L6Patch`'s
writer updates metadata and iterates a model `HashMap`. Other controls,
bundle selections, and complete original writer ordering remain open.

`L6SharcToneParamMap.GetModelParamForGroup` calls `GetFXParam`, whose selector
switch maps the registered effect controls to parameter IDs and calls
`L6Model.FindParam`. PODxt keeps creation enabled for Stomp as well as Mod,
Delay and Reverb. This does not supply firmware companion defaults.
`L6Editor.SetCurrentPatch` adopts the selected patch and then calls
`UpdateAllControls`; `_UpdateAllControls` runs the router before the initialized
editor's `OnUpdateAll`. `OnUpdateAll` updates the overlays, EQ graph, block
routing, amp and Variax panels and Tweak list in that order. `UpdateRoomOverlay`
reads the cab model and amp enable; `UpdateEQ` reads the eight band controls;
`UpdateBlockToggles` reads pedal and effect routes; `UpdateAmpPanel` reads amp
enable; and `UpdateTweakParamMap` reads four effect models before the Tweak
list asks for definitions selected by model layouts. The initial `OnInit`
block-toggle update occurs before `SetupAllPanels` and may refer to an earlier
current patch. The empty-tone oracle covers representative Tweak-selected and routing reads.
An offline fixture checks that all selectors in the 84 recorded Live effect
Tweak layouts are already initialized and do not add records when read. Other
model-specific post-router behavior and complete mutation effects still need
independent fixtures before claiming full parity.

| Domain | Line 6 Edit 3.06 source | Offline status and remaining scope |
| --- | --- | --- |
| Amp | `L6PODxtParamMap.GetAmpModelList`; `L6SharcToneParamMap.GetAmpParam` / `GetAmpParamDef`; `L6SharcTonePercentFormat.FromString`; `L6ValueRange.DeNormalize` | Partial: model selection and six existing percent records; empty, garbage and `inf` are rejected without changing the prior value; `NaN` is retained for float ranges, and signed `Infinity` clips to the endpoint. GUI and CLI are covered. Missing-model and missing-record views, explicit edits and single-tone amp initialization are covered; other source initialization persistence and companion defaults remain pending. |
| Cab | `L6PODxtParamMap.GetCabModelList`; `L6SharcToneParamMap.GetCabParam` / `GetCabParamDef` and `GetAIRParam` / `GetAIRParamDef`; `L6SharcTonePercentFormat.FromString`; `L6ValueRange.DeNormalize` | Partial: existing model selection and room level; typed room percentages follow the same Java parse and endpoint rules in GUI and CLI. Missing-model and record edits are covered; other source initialization and companion defaults remain pending. |
| Mic | `L6SharcToneParamMap.GetCabParam` / `GetCabParamDef`; `L6SharcToneEditor.SetupMicPanel`; `L6Model.FindParam` | Partial: existing ordinal selection and cab-specific labels; opening a Live editor creates a missing mic parameter as integer zero in its editable draft. Duplicate valid IDs read and edit the last matching record, as `FindParam` does; short opaque records remain protected. |
| Stomp | `L6PODxtParamMap.GetStompModelList`; `L6SharcToneParamMap.SetupStompLayouts` / `GetFXParamDef`; `L6SharcTonePercentFormat.FromString` | Partial: existing model, percent controls, SYNWAVE, Harmony and Whammy; typed percent input uses source Java parsing and endpoint bounding; other records and model companions need evidence. |
| Mod | `L6SharcToneParamMap.SetupModLayouts` / `GetFXParamDef`; `L6SharcTonePercentFormat.FromString`; `L6AX3ParamFormats.Init`; `L6RangeFormat.TranslateFromDisplayedValue` / `TranslateToDisplayedValue` | Partial: existing model, speed/note, mix and mapped controls; speed clips to 0.1–15 Hz and typed percent input uses source Java parsing and endpoint bounding; P5 has no Live layout, companions pending. |
| Delay | `L6SharcToneParamMap.SetupDelayLayouts` / `GetFXParamDef`; `L6SharcTonePercentFormat.FromString`; `L6AX3ParamFormats.Init`; `L6RangeFormat.TranslateFromDisplayedValue` / `TranslateToDisplayedValue` | Partial: existing model, time/note, mix, mapped controls and HEADS/BITS; time clips to 20–2000 ms and typed percent input uses source Java parsing and endpoint bounding; P5 has no Live layout, companions pending. |
| Reverb | `L6SharcToneParamMap.SetupReverbLayouts` / `GetFXParamDef` / `GetFXParam`; `L6Model.FindParam`; `L6SharcTonePercentFormat.FromString` | Partial: existing model, mix and mapped decay/tone/predelay; opening a Live editor creates missing selected-model parameter records as integer zero in its editable draft, matching `FindParam(create=true)`; typed percent input uses source Java parsing and endpoint bounding. Opaque or unrecognized records remain protected; companions pending. |
| Compressor | `L6SharcToneParamMap.GetCompParam` / `GetCompParamDef`; `L6AX3ParamDefs.Init`; `L6AX3ParamFormats.Init`; `L6RangeFormat.TranslateFromDisplayedValue` / `TranslateToDisplayedValue`; `L6SimpleFormat.FromString` | Partial: existing gain and threshold use the original 0–16 dB and -63–0 dB mappings; float NaN remains NaN, infinities clip to endpoints and Java integer conversion of NaN yields raw zero; missing-record edits are covered; source initialization on read and hardware behavior pending. |
| EQ | `L6SharcToneParamMap.GetEQParam` / `GetEQParamDef`; `L6AX3ParamFormats.Init`; `L6NinePointTableFormat.TranslateFromDisplayedValue` / `TranslateToDisplayedValue`; `L6RangeFormat.TranslateFromDisplayedValue` / `TranslateToDisplayedValue` | Partial: four existing bands and reset; typed frequencies clip to each band’s source table and gains to -12.8–12.6 dB; float NaN follows the source range/simple conversion, while nine-point table NaN is rejected; missing-record edits are covered; source initialization on read, other device models and hardware behavior pending. |
| Wah | `L6SharcToneParamMap.GetWahPedalParam` / `GetWahPedalParamDef`; `L6SharcTonePercentFormat.FromString` | Partial: existing model, position and enable; typed position follows source Java parsing and endpoint bounding; missing-record edits are covered; source initialization on read and companion defaults pending. |
| Volume pedal | `L6SharcToneParamMap.GetVolPedalParam` / `GetVolPedalParamDef`; `L6SharcTonePercentFormat.FromString`; `L6ValueRange.DeNormalize` | Partial: existing level, minimum and pre/post; typed level and minimum percentages follow source Java parsing and endpoint bounding in GUI and CLI. Missing-record edits are covered; source initialization on read pending. |

## What this librarian does

Line 6 Edit 3.06 `L6BundleBrowser.NewFolder` creates an unlocked empty
`L6PatchBank` after validating a nonempty name of at most 32 UTF-16 units.
`L6BundleBrowser.Delete` confirms deletion, removes selected unlocked banks,
and inserts `New Folder` if the collection would otherwise have no banks. The
existing typed librarian actions and `podxt library add-folder` / `delete`
share this behavior. The synthetic Line 6 Edit Java reader oracle reopens
`.l6c` and `.vwb` copies after creating and deleting an empty folder, including
a five-tone, three-folder fixture with even unknown chunks.

`src/pod_preset.rs` accepts one `FORM/L6PA`, `FORM/L6FS`, or `FORM/L6AS` file
whose PINF target is `0x0003000A`. A Variax-family id is a cross-family
rejection. Any other id is rejected and is not treated as a decoded PODxt Live
tone. The individual-tone GUI library is a list of those files.
`PodBundleLibrary` also opens existing Workbench L6BA/L6CO banks and collections
when every contained preset is a PODxt Live tone. It provides selected-tone
editing, dirty tracking, revert and atomic non-overwriting save-copy while
retaining the original bundle structure. Its POD-specific IFF framing validates
embedded tones with `PodTone` rather than routing them through the stricter
guitar `PresetFile` semantic parser; duplicate records and unrelated short
opaque PARM children therefore remain inspectable and preservable under the
POD contract. Ambiguous targeted controls still reject. It rejects empty and
mixed-target bundles for editing. A separate metadata-only view browses collections mixing PODxt Live and PODxt/PODxt Pro without enabling edits or device operations. The GUI now lists bank/preset locations, supports selection
across banks, and saves or discards edits for the collection as a whole. It can
duplicate, remove, and reorder existing tone entries only inside an existing
`FLDR` in an `L6CO` collection. Each operation splices complete existing tone
spans, preserves all other child spans and their relative order, updates the
affected `LIST` and root `FORM` lengths, then reparses a candidate before commit.
The 16 MiB cap and zero-tone rejection apply transactionally. Folder names,
container types, unselected tones, opaque children, and original padding remain
byte-preserved. Selection and pending CAB choice state refresh after an operation;
collection dirty, save-copy, revert, and quit handling track membership changes.
The offline CAB/MIC editor retains its existing L6AS path and adds a separate
strict L6PA path. L6PA editing requires a complete 76-byte target/profile PINF,
one existing CAB with exactly 12 MINF bytes, a source-listed current CAB id,
and one canonical existing integer MIC PARM id 0. CAB requests are limited to
the 25 unconditional ids; numeric MIC choices are `0..=3` for either known
class. Each operation validates before no-op handling, edits a clone, reparses,
checks that only its selected four-byte word changed, and publishes only on
success. GUI CAB stages are bound to the document generation, tone index and
original bytes. These edits do not replace/create records, repair invalid MIC
data, test installed-pack entitlement, or establish vendor-runtime/device
behavior. Synthetic r4 full-file before/after cases and admission failures are
covered separately from the unchanged L6AS tests.
`L6BA` roots and `BANK` containers do not expose the folder Duplicate/Remove
controls. A separate admitted offline operation
reorders existing type-0 `L6PA` tones only within one nonempty `BANK` of an
`L6BA` file, and only when every recognized patch in that bank has PODxt Live
PINF target `0x0003000a`. It preserves complete tone token bytes and padding,
opaque sibling tokens in their original positions, metadata, other banks, and
root/bank lengths. It constructs and reparses a candidate before replacing
library state. `L6BA/FLDR`, `L6CO/BANK`, folders, empty banks, `L6FS`, `L6AS`,
other targets, cross-bank moves, duplicate/remove, and creation/deletion remain
rejected or unavailable. This does not establish a physical bank-slot layout or
device acceptance. Static Line6Edit 3.06 references are
`L6Bundle.GetBanks/SetBanks`, `L6PatchBank.GetPatches/SetPatches`,
`L6PatchTree.DropPatch`, and
`L6PatchTree$BundleStructureValidator.ValidateChangeBankStructure`; they support
ordered membership and proposed-structure validation. They do not establish
the Rust operation's byte-preservation contract or device acceptance. This is a
conservative Rust byte-preserving policy, not vendor writer equivalence. Offline
synthetic regressions cover unequal-length tones, opaque siblings, unchanged
enclosing lengths, roundtrip, unsupported root/bank/patch types, save collision,
selection, pending choices, and quit cancel/save/discard. Pinned Rust 1.99.1 local
validation passed `cargo test --all-features` (261 library, 41 GUI, 26 integration
tests; 328 total), Clippy with warnings denied, and formatting; configured exact-head
checks are pending. Bundle files are
bounded to 16 MiB before UI reads. The path is checked before open,
the opened handle is checked again, and the reader consumes no more than the
ceiling plus one sentinel byte if the file grows during reading. The public
parser rejects files over the same cap, and edits that would grow a collection
past it fail before allocating or changing the library baseline. This is an
application safety cap, not a recovered Workbench or Line 6 limit.

The PINF name edit uses the same 32-unit NUL and length rule as the guitar
renamer. Six host-scale edits are available for Drive, Bass, Mid, Treble,
Presence, and Channel Volume in amp slot `0x00030000`, for the 106 non-No-Amp
IDs from the 107-entry `AMP_MODELS` returned by PODxt Live
`GetAmpModelList`. The source maps these controls to float PARM identifiers
`0x00100003`, `0x00100000`, `0x00100001`, `0x00100002`, `0x00100004`, and
`0x00100005`, respectively. Their finite host scale is 0 through 1; this does
not claim a device-accepted range or physical behavior. Each edit requires the
exact serialized prefix `0x3f`, type 1, a present parameter and a PINF
device-version word at least `3.00` under this offline profile. It patches only
the last matching parameter's four value bytes, following the source reader's
reverse lookup; it does not create a missing parameter or rewrite the
surrounding file. Unknown IDs, unsupported prefixes/types, opaque amp PARM
chunks, missing controls, out-of-domain values, No Amp and ids outside the
provider catalog remain uneditable. This source catalog does not establish
installed-pack entitlement or physical applicability. `document::save_new`
writes a new copy and refuses to replace an existing path. The guitar document
refuses to open or rename a PODxt Live target, including a bank that contains
one.

## Separate Line6Edit 3.06 host-scale contract — 2026-11-19

Static analysis of the separately supplied Line6Edit 3.06.0 original (11,742,080
bytes; SHA-256 `426ddbb1559f445bfc8d0c29c316c80fe19f9bf8ff2e71d61b065342783dbe24`)
found the PODxt device and parameter-map classes missing from the archived
Workbench application packages described below. The source chain and relevant
methods are recorded in the [source-to-operation matrix](podxt-live-control-matrix.md).
This positive result supersedes the earlier broad wording about unavailable
value editing; it leaves the historical Workbench-package observations intact.

Static Line6Edit 3.06 source maps selector positions in Stomp slot `0x00020003`
to semantic PARM ids `0x00100000 + position`. Rust exposes 86 source-derived
percent controls across all 31 PODxt Stomp model layouts. The original 16 are
`0x02000002` Sustain/Level,
`0x02000003` Level/Sustain, `0x02000004` Sustain/Level, `0x02000005`
Sensitivity/Level, `0x02000006` Amount/Level, `0x02000007` Ramp/Depth;
`0x02050000`, `02`–`05` Drive/Gain/Tone; `0x02050001` Drive/Treble/Gain/Bass;
`0x02050006` Drive/Contour/Gain/Mid/Mid Frequency; `0x02050007`
Gain/Bass/Treble/Mid/Mid Frequency; `0x02050008` Bass/Treble/Drive/Gain; and
`0x02050009` Drive/Tone/Blend, with selector position 3 left empty. The
additional layouts expose these scalar percent fields: `0x020a0000` Sensitivity
and Q at positions 1/2; `0x020a0001`, `03`–`06` Filter/Decay/Mix at positions
2/3/4; `0x020a0002` and `09` Filter/Attack/Mix at positions 2/3/4;
`0x020a0007` and `0c` Mix at position 4; `0x020a0008` and `0d` S1OG/S2OG/Mix
at positions 1/2/4; `0x020a000a` Sensitivity/Q at positions 2/3; `0x020a000b`
Decay/Sensitivity/Q at positions 1/2/3; and `0x020a000e` Position/Mix at
positions 1/4. SYNWAVE is a typed eight-choice association for models `0x020a0001`,
`0x020a0002`, `0x020a0003`, `0x020a0004`, `0x020a0005`, `0x020a0006`,
`0x020a0007`, and `0x020a000c`; model `0x020a0009` uses separate percent WAVE.
The Stomp `0x020a000e` WHAMMY_INTERVAL Heel and Toe knob positions are editable
offline through their existing type-1 PARM records: Heel selector/PARM
`0x00030002`/`0x00100002`, Toe `0x00030003`/`0x00100003`. This operation takes
a finite normalized editor knob position in `[0,1]`; it does not parse the
separate formatted display text or assign semitone/physical units. The
source-backed float32 operation multiplies by `63.75`, truncates toward zero,
then multiplies by the float32 reciprocal `0x3c808081`, preserving each
rounding stage. Imported finite values remain raw until an explicit edit.
GUI and CLI inspection additionally show the source-derived clipped, rounded
integer label with a positive sign, without changing either edit path.
The distinct Stomp layout `0x020a0009` also exposes typed nine-choice
`HARMONY_1M335` and `HARMONY_1457` associations at semantic PARMs
`0x00100001` and `0x00100002`. Both use controller keys
`0,16,32,48,64,80,96,112,127` and the exact float32 words documented in the
[control matrix](podxt-live-control-matrix.md); their interval labels remain
separate. This does not add key 127 to SYNWAVE. Each harmony edit requires
exactly one recorded matching canonical float PARM on a PODxt Live target
version `>=3.00` and exactly one Stomp model `0x020a0009`; duplicate semantic
PARMs remain preserved on read but getters and edit paths reject them rather
than selecting the last record. Only the selected value word changes. Unknown finite
words display as unknown and stay raw until a choice is explicitly staged and
applied. Nonfinite existing words, opaque model records and failed target
guards reject mutation. The GUI requires an explicit Apply button for either
selector, and pending values are isolated by tone and control.
The SYNWAVE
association choices use exact f32 values from the source's controller-key
conversion, in the shown order:

| Choice | Controller key | f32 bits |
| --- | ---: | --- |
| WAVE 1 | 0 | `0xbb810204` |
| WAVE 2 | 16 | `0x3df9f3e8` |
| WAVE 3 | 32 | `0x3e7dfbf8` |
| WAVE 4 | 48 | `0x3ebf7efe` |
| WAVE 5 | 64 | `0x3f000000` |
| WAVE 6 | 80 | `0x3f204081` |
| WAVE 7 | 96 | `0x3f408102` |
| WAVE 8 | 112 | `0x3f60c183` |

The first choice is negative; discrete selection does not use the percent
formatter or clamp to the nominal `0..=1` definition. The percent definitions
use finite host-scale floats `0..=1`; their labels do not establish physical
units. Rust applies target/version/prefix/type/range checks and a four-byte raw
patch to those percent controls. The bounded four-band EQ frequency/gain graph
edit is available for existing canonical records. The separately source-backed
AMP and non-Bass PODxt EQ stored enable flags are editable offline on an existing
unambiguous target model. AMP control `0x40010001` requires exactly one model in
slot `0x00030000` and intentionally has no additional model-ID allowlist; EQ
control `0x40090000` requires model `0x020c0002` in slot `0x00030004`. Both
require PINF target `0x0003000A`, host profile version at least 3.00, a parsed
MINF body range of at least 12 bytes, and current enabled byte exactly `0x00`
or `0x01`. Getters and setters validate the actual MINF body range, not the
file boundary, so IFF padding and following-chunk bytes can never stand in for
the flag. A typed boolean changes only MINF body byte 11 and corresponding
in-memory metadata. Missing/duplicate/
wrong EQ targets, short MINF and noncanonical current bytes reject atomically.
The edit preserves model id, slot, ordinal, reserved bytes, MINF tail, all PARM
children and surrounding file bytes; it does not create or replace models or
parameters and makes no bypass/audio/device-effect claim. A strict offline
four-band EQ reset is available for existing canonical L6PA EQ records only;
it validates the whole target, updates the eight existing float words atomically,
and never creates records or sends data. EQ reset transmission and cab
controls remain unavailable. This allowlist does not establish installed-pack
entitlement, device acceptance or physical behavior.

The provider also maps 52 percent controls across its 24 Mod layouts in slot
`0x00020004`: Depth, Bass, Treble, Feedback, Manual, Pre-delay, Wave, Tone, Q,
Frequency, Flutter, and Distortion, only at the model-specific positions in
`SetupModLayouts`. These selected `FXParams` definitions are finite `0..=1`
floats using the percent formatter. Rust requires the matching existing model
and PARM record and edits only its four value bytes. The percent labels do not
assert physical units or device acceptance.

Its 15 Reverb layouts in slot `0x00020006` expose 42 percent fields: Dwell and
Tone at positions 1/2 on the first three models, and Pre-delay, Decay, and Tone
at positions 0/1/2 on the remaining twelve. Their selector IDs and semantic
PARM IDs use the family-specific mapping from `GetFXParamDef` and `GetFXParam`;
the Rust table preserves that distinction. The selected definitions are finite
`0..=1` PERCENT floats. Edits require the corresponding existing record and
change only its value word. These host scales do not establish physical units
or device acceptance.

The 14 Delay layouts in slot `0x00020005` expose 37 scalar percent fields.
`SetupDelayLayouts` selects Feedback, Mod Speed, Depth, Speed, Bass, Treble,
Flutter, Drive, Offset, Feedback Left/Right, Spread and Tone by model and
selector position. The selector family uses `0x00050002 + position`; its
semantic PARM ids are `0x00100000 + position`. Source association formats for
HEADS/BITS and the dedicated Delay time/note/mix/xover selectors are outside
this numeric allowlist. The exposed `FXParams` are finite `0..=1` PERCENT
floats and edits patch only the selected existing PARM value word.

## Bounded Delay NOTE/TIME writer

`PodTone` and the offline session/library APIs support the source-listed Delay
NOTE choices (Off through sixteenth triplet) and explicit Delay TIME in
milliseconds. The GUI stages one choice per selected tone and requires Apply;
switching tones clears pending state. Apply remains local and unsaved until the
normal tone save-copy operation. The operation edits existing canonical PARM
records only, preserves all other bytes, and rejects missing, duplicate,
opaque, wrong-type, noncanonical, out-of-range, or ambiguous controls without
partially changing the tone. NOTE choices require the source-matched Delay and
Mod model context; active synchronized values also require the canonical
System/Tempo context. A Delay NOTE selection refreshes active Mod SPEED;
positive Delay NOTE also refreshes Delay TIME. Off preserves Delay TIME without
reading it. The TIME operation validates its displayed 20–2000 ms range and
does not depend on or change Mod/System state. Neither operation creates
model/parameter records.

The NOTE-to-time arithmetic follows the recovered `Note2TimeSpeed` float steps
and `RangeFormat` interpolation precision, including f64 conversion of the
display-value numerator and a f32-computed range denominator. Synthetic tests
compare literal raw float words at BPM 30, 120, and 240 for every positive NOTE
choice. All 14 supported Delay models are also checked in both primary and
fallback slots against complete expected buffers, including unrelated records,
model tails and odd padding. These are source-compatible calculations and
synthetic regression results, not captured device values, audio equivalence, or
proof of device acceptance. The bounded writer and GUI were implemented on the
issue branch. The historical code head
`1cb466fcd623ad63aca41eb231374c70efcf9058` passed all four configured checks
with 274 library, 44 GUI, and 26 integration tests per functional profile (344
total); Clippy and format passed. The correction code head
`2c95bd4d28fc09193b5127f9a9412244c424843f` passed all four configured checks
with 278 library, 46 GUI, and 26 integration tests per functional profile (350
total). Its exact-head run IDs are recorded in the PR description. This later
documentation-only evidence correction does not change those code results or
claim that the follow-up documentation was rerun. A later implementation adds
the conservative System default-id gate and bounded Mod NOTE/SPEED operations;
its local full suite currently passes 284 library, 47 GUI, and 26 integration
tests (357 total, 0 doc tests). Configured exact-head checks for that changed
implementation have not yet run.

An applied name is unsaved until that tone's copy is written. Quitting asks
to save, discard, or keep editing, one tone at a time. Cancel, or a save that
is cancelled or refused, keeps the edit and leaves the application open.
Saving or discarding one tone does not clear another. Closing the tone window
keeps the in-memory library. The guitar unsaved-changes dialog is unchanged,
and confirming it does not close while a tone is still unsaved.

The session operations `OpenPodPreset` and `EditPodPreset` are offline for the
PODxt Live role and unsupported for the Variax 600 role. Physical operations
stay locked. `LIVE_BACKEND_INITIALIZER` stays `None`. The GUI window is
"Offline PODxt Live tones". A load reads a regular file only, and only after
the metadata check. A directory, pipe, or device node is not opened.

Files above 1 MiB are refused. That ceiling is an application bound, not a
recovered Line 6 limit.

## Parameter domain boundary

For the admitted controls, static Line6Edit source identifies `L6PODxtDevice`,
`L6PODxtParamMap`, the PODxt amp model catalog and shared amp selectors, all 31
Stomp model layouts, the selected `L6AX3ParamDefs` definitions, and
`L6SharcTonePercentFormat`. The formatter maps finite host
values through percent text and its quantizer is a no-op; display labels are
derived through a 7-bit conversion. Rust edits the underlying finite float
without treating those display labels as a supported integer grid. Other
PODxt Live model/effect controls remain unresolved. This is a dated static
source result, not an executed vendor oracle. See the
[source-to-operation matrix](podxt-live-control-matrix.md) for the admitted
scope and remaining workflows. This is static source analysis plus independent
Rust behavior, not an executed vendor oracle, device acceptance test, or
installed-pack entitlement result. No DLL was loaded, no installer was run,
and no device was opened.

Three earlier Stomp-specific Rust test methods cover the admitted fields across
all 31 model layouts, rejection, and library revert/copy-collision/reopen
behavior. This change adds five source-contract core test methods for typed
WHAMMY_INTERVAL Heel/Toe position editing, float32 fixtures and transition
neighbors, fixed points, rejection, preservation and library/bundle save/reopen;
two GUI methods cover direct-tone and bundle dirty/save/reopen/quit paths.
Separate Mod, Delay and Reverb tests cover source-listed layout mappings and
focused independent semantic-id, complete-file preservation, family-specific
transactional rejection, and saved/reparsed output cases. The headless egui
slider/quit-guard test exercises the admitted controls. These are synthetic Rust
behaviors, not a physical compatibility test or vendor runtime oracle.
Exact-head configured checks are tracked separately.

The [POD Farm 1.12 source-recovery milestone](../archive/pod-farm/pod-farm-112-source-recovery.md)
uses a separate original and remains a historical negative for that package's
control applicability. It does not negate the independently admitted
[Line6Edit 3.06 contract](podxt-live-control-matrix.md), and it grants no
hardware access.

- `new L6ParamDefinition(` occurs only in
  `analysis/decompiled/mac/modules/variax/device/L6VariaxParamDefs.java`,
  `analysis/decompiled/mac/modules/variaxacoustic/device/L6VariaxAcousticParamDefs.java`,
  and the matching Windows files. Those ranges are the Variax editor in
  [parameter domains](parameter-domains.md). They are not applied to a PODxt
  PARM id. `extends L6ParamMap` occurs only in the two matching `ParamMap`
  classes. `GetParamMap` implementations were found on `L6VariaxDevice` and
  `L6VariaxAcousticDevice` only.
- Mac and Windows `L6EditorAppDeviceMap` are identical. Device 196618 is
  named `modules.sharctone.device.podxt.L6PODxtDevice` and
  `modules.sharctone.editor.L6SharcToneEditor`. No class or Java file with
  either name is present in the inspected Workbench `windows-app`, `mac-jar`,
  or decompiled trees; the corresponding Workbench archives list no
  `sharctone` entry. This is specific to those Workbench packages. The distinct
  Line6Edit 3.06 source supplies the positive, limited control contract above.
- Mac and Windows `L6ModelParam.java` are identical. `ReadIFFChunk` keeps
  the low 24 bits of the first word, the type word, and the raw value bits.
  The file defines id-class constants and no minimum, maximum, unit, or
  name. `GetBooleanValue` is `m_value != 0`. That comparison is not a
  recovered knob domain and is not used as one. The `0x3F` write prefix is
  a stored tag, not a range. `L6ParamDefinition.java` and
  `L6ParamFormat.java` also match across mac and Windows.
  `L6ParamFormat`, `L6SimpleFormat`, `L6FormatPercent`, `L6TwoStateFormat`,
  and `L6AssociationFormat` are generic formatters. No PODxt id is passed
  to them. `L6PatchTemplate` returns `L6TE` and contains no PODxt domain.
- The firmware resource directory in [firmware map](../research/firmware-map.md) has
  486 name pairs. The first record is "No Amp"/"Bypass". Those are resource
  names, not PARM units or ranges. This milestone did not re-decode firmware
  and does not edit region 17.
- Product icons, driver archives, and PNG panels were not treated as
  parameter tables.

## What stays undecoded

- Unmapped parameter ranges, physical units, device-accepted domains, and
  controls outside the admitted Line6Edit host-scale subset. A raw PARM still
  shows its id, type, and bits. Unsupported values are not edited. The admitted
  edits do not establish hardware acceptance or physical behavior.
- PARM chunks whose length is not 12 bytes.
- Model ids the PODxt Live name path does not return. They stay raw.
- Slot ids outside `kGPXTSlot_*`. A known slot can still hold an unnamed
  model. A cab slot inside L6PA or L6FS keeps the Cab role and is not
  presented as the tone's cab model.
- The MINF enabled flag reads as signed Java `Read8() > 0`; bytes `0x80`
  through `0xFF` display as disabled and are preserved on read. Only explicit
  admitted AMP/EQ edits replace a canonical `0x00`/`0x01` byte at body offset
  11, and only when that byte lies within the parsed MINF body. Short 8–11-byte
  MINFs remain readable, but getters and edits reject even if padding or the
  next chunk begins with `0x00`/`0x01`. Noncanonical values remain visible with
  their source interpretation but disable the toggle and are never normalized.
  This flag is not a bypass
  meaning. Model id `0x7fffffff` has the asset name "Bypass" from
  `GetAssetName`; that name is a different field. The displayed ordinal is
  the signed Java value. Ordinal, reserved bytes and MINF tail stay unchanged.
- `L6BA` / `L6CO` libraries, `L6TE` templates, and `L6GP` patches.
- Firmware region 17 and the 486-name resource directory in
  [firmware map](../research/firmware-map.md). Those are image structures, not this tone
  file. They are not edited.
- Live transmission, preset switching, and device backup.

The firmware resource names "No Amp" and "Bypass" are not this asset table.
Some names in the table, including POD 2.0 ordinals, `BX-` model ids, and
acoustic-body ids, are returned by fall-through switches in `GetAssetName`.
They are lookup results for those ids. They are not a claim that PODxt Live
implements every one of those models.

## Bounded Mod NOTE/SPEED editing

The offline tone, library, bundle, session and GUI now expose existing-record
Mod NOTE choices and explicit Mod SPEED input in Hz. Mod NOTE Off preserves
SPEED without reading it. A Mod NOTE selection refreshes active Delay TIME;
positive Mod NOTE also refreshes SPEED. Active values require canonical
existing records and a System model at slot `0x00010000` with id `0x3e700000`
and Tempo in 30–240 BPM. Manual SPEED requires valid existing Mod NOTE/SPEED values,
converts 0.1–15 Hz through the recovered range conversion and clears a positive
NOTE; it does not require Delay or Tempo context. All operations reject
ambiguous or unsupported context before mutation and preserve every untouched
byte. The GUI stages changes per tone and applies or discards them explicitly.

### Existing-slot Mod model ID

The offline tone, library, bundle, session, and GUI also expose an explicit
existing-slot Mod model-ID change. It is limited to FORM/L6PA for PODxt Live
and the existing host-profile floor. Exactly one current model must occupy
primary slot `0x00020004` or fallback slot `0x00050003`; the unique MINF body
must be at least 12 bytes. The 11 unconditionally available source choices
`0x02030004..=0x0203000e` are requestable. Thirteen source Pack-4-gated IDs are
recognized only as current values, so they can transition directly to an
admitted choice but cannot be requested, including as same-ID operations.
Apply changes only the MINF model ID and retains all parameters and unknown
bytes; it never resets parameters or contacts hardware. A changed model
invalidates only staged Mod NOTE/SPEED edits. Invalid and same-ID operations
preserve those staged edits. The complete independent synthetic vector and
source/application boundary are recorded in the
[model-selection contract](pod-model-selection-contract.md).

The System id gate is a deliberately conservative application scope based on
the recovered source default, not a claim that the original getter rejects
other existing ids. Existing `0x3e800000` and unknown System ids remain
losslessly readable but cannot authorize positive NOTE edits. Delay positive
NOTE edits use the same corrected gate; Delay Off and explicit TIME retain
their operation-specific dependencies. Source-backed formulas and literal
synthetic expectations are recorded in the [control matrix](podxt-live-control-matrix.md).
