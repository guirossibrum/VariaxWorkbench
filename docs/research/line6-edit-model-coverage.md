# Line 6 Edit 3.06 model coverage

[#481](https://github.com/guirossibrum/VariaxWorkbench/issues/481) compares the 13 models in the release list with Workbench at `c46d6f2b`. The PODxt Live is the only one of these models admitted by the Workbench editor. The other twelve have no verified end-to-end editor route.

**Static** means observed in local Java CFR output, driver declarations, or the Rust source. **Inferred** identifies reuse or a connection indicated by those sources. **Unverified** identifies a physical behavior, route, version, or detailed mapping that still needs evidence. The audit did not run either editor against a device. Java references below name classes and methods from the local Line 6 Edit 3.06 Windows CFR tree. The 33 classes listed in the packet matched their local macOS CFR counterparts byte for byte. IDs in the model table are Java product IDs. A USB ID, an identity reply, a tone-file target and a message member byte each need their own validation.

Byte layouts for [#482](https://github.com/guirossibrum/VariaxWorkbench/issues/482)–[#501](https://github.com/guirossibrum/VariaxWorkbench/issues/501) are in [research/line6-edit-models.json](../../research/line6-edit-models.json). `scripts/check_line6_edit_models.py` checks that packet against the local CFR hashes.

## Model inventory

**Static registration.** `L6EditorAppDeviceMap.GetEntryForDeviceID` and `L6ProductConstants.GetNameForID` identify the classes below. The Sharc fallback `L6OtherSTDevice` is disabled by default and covers none of these explicit registrations. Vetta family constant `0x00030000` is distinct from the two registered Vetta II IDs. The map also has unrelated Variax entries outside the 13-model release list.

T/A/F means Tones, Amp Setups and FX Setups. Counts are editor topology from the device constructors. USB PIDs in this table have vendor ID `0x0e41`. A native USB declaration describes legacy device discovery, while Java editor actions use an `L6MIDIManager` port pair. `L6EditorApp` has a preference for USB discovery. None of the additional native endpoints or MIDI interface routes were verified here.

| Model | Static Java ID and classes | Static topology and differences | Connection evidence and Workbench coverage |
| --- | --- | --- | --- |
| PODxt Live | `0x0003000A` (196618), `L6PODxtDevice` / `L6SharcToneEditor` | T/A/F 128/107/64. Guitar XT maps and pack checks. Live layout, Variax and footswitch controls. | Static USB `4650`. Existing scoped USB and Linux ALSA paths, Live 3.01 identity, editor/CLI, Tone Locker, tuner, linked guitar and Live-target file handling. See the parity audit for individual path status. |
| PODxt | `0x00030002` (196610), `L6PODxtDevice` / `L6SharcToneEditor` | Same topology, model arrays, packs, parameter and patch classes as Live. Desktop branch omits Live panel, including its linked Variax controls. | Static USB `5044`. **Inferred** direct reuse of shared XT codec and editor workflows with the desktop layout. Missing profile, identity/version and member handling, native route evidence and file-target acceptance. |
| PODxt Pro | `0x00030005` (196613), `L6PODxtDevice` / `L6SharcToneEditor` | Same guitar XT topology and pack logic. Pro branch adds loop control and omits Live Variax panel. | Static USB `5050`. **Inferred** same shared workflow reuse as desktop, plus a Pro control and artwork delta. Missing Pro-target files, identity/member, route and loop transcript. |
| Bass PODxt | `0x00030006` (196614), `L6BassPODxtDevice` / `L6SharcToneEditor` | T/A/F 64/29/64. Bass maps and desktop layout. No Live Variax panel or Pro loop toggle. | Static USB `4250`. **Inferred** Sharc session, transfer structure and widgets reusable. Missing Bass wire semantics, topology, file admission, model/layout data and native route. |
| Bass PODxt Pro | `0x00030007` (196615), `L6BassPODxtDevice` / `L6SharcToneEditor` | Same Bass topology and parameter branch. Pro loop toggle, no Live Variax panel. | Static USB `4252`. **Inferred** same reuse as Bass desktop plus common Pro control presentation. Missing per-member identity/files, route and Bass Pro loop evidence. |
| Bass PODxt Live | `0x0003000B` (196619), `L6BassPODxtDevice` / `L6SharcToneEditor` | Same Bass topology and parameter branch. Live Variax panel and amp/comp footswitch toggle. The extra XT-only control in that panel is omitted. | Static USB `4642`. **Inferred** shared Live panel structure. Missing Bass Live profile, file/wire data and route. Physical linked-guitar capability and compatibility with our relay remain **unverified**. |
| Flextone III | `0x00030003` (196611), `L6Flextone3Device` / `L6SharcToneEditor` | T/A 36/32. Smaller amp and effect catalogs, no FX Setup bank or Live Variax panel. Loop toggle and compressor control. | **Inferred** external bidirectional MIDI interface route. Shared Sharc patch framing and generic editor pieces apply with new topology, model data and read completion policy. Missing profile and tested MIDI routing. Direct USB and physical preset/control behavior **unverified**. |
| HD147 | `0x00030004` (196612), `L6HD147Device` / `L6SharcToneEditor` | T/A 36/32. Shares cab, mod, delay and reverb arrays with Flextone III and has its own amp list. Loop toggle. Compressor uses the two-knob guitar layout; Flextone III uses the single knob. No FX Setup bank or Live Variax panel. | **Inferred** same external MIDI route class and shared Sharc work as Flextone III. Missing separate profile, labels/art, identity, catalog and model-specific behavior evidence. Direct USB **unverified**. |
| Vetta II Combo | `0x00030008` (196616), `L6VettaDevice` / `L6VettaEditor` | User/Factory 64/64 (U1A–U16D and F1A–F16D). Vetta-specific dual amp editing, globals, pedals and Variax panels. Distinct transcoder and patch manager. | **Inferred** external bidirectional MIDI interface. **Static** manual evidence names a VDI guitar connection. Workbench shell and IFF primitives apply. Missing Vetta codec, model/editor, identity, bank policy, native route and separate VDI evidence. |
| Vetta II Head | `0x00030009` (196617), `L6VettaDevice` / `L6VettaEditor` | Same Vetta constructors and topology. Device ID retained in device and decoded patch. | **Inferred** same family implementation and external MIDI route as Combo. Missing Head admission, routing, presentation and per-model test card. Physical Combo/Head interchangeability **unverified**. |
| POD 2.0 | `0x00000300` (768), `L6POD2Device` / `L6POD2Editor` | Tones 36 only (1A–9D). POD2 controls, one FX model with model-dependent parameters and separate delay/reverb handling. No Live Variax panel. | **Inferred** external bidirectional MIDI interface. Workbench shell, history and IFF primitives apply. Missing POD2 codec, editor, topology, identity and route. |
| POD Pro | `0x00000400` (1024), `L6POD2Device` / `L6POD2Editor` | Same 36-slot topology and POD2 parameter map. The POD2 decoder normalizes the incoming tone's file target to POD 2.0. | **Inferred** shared POD2 editor and MIDI interface route. Missing selected Pro identity, display and route fixtures, including wrong-model refusal despite normalized file identity. |
| Flextone II | `0x00000200` (512), `L6POD2Device` / `L6POD2Editor` | Same 36-slot topology and POD2 parameter map and file-target normalization. Separate product identity from POD 2.0/Pro. | **Inferred** shared POD2 editor and MIDI interface route. Missing amplifier identity, addressing and route fixtures. Physical differences in control ranges and available configurations **unverified**. |

Guitar XT USB IDs are documented in the [Windows driver audit](driver-windows-podxt.md). The Bass IDs come from `l6bodxt.inf` in the locally extracted 4.2.7.7 driver archive. Vetta VDI evidence is in the [cross-product notes](line6-cross-product-evidence.md). External-MIDI entries are route candidates for research. The Java classes prove editor MIDI behavior. A physical port, an approved interface pairing and OS endpoint bindings still need independent evidence.

## Protocol, controls and files

### Sharc Tone

- **Static shared flow.** `L6SharcToneDevice`, `L6SharcTonePatchManager.RequestPatch` and `L6SharcToneMIDITranscoder.EncodePatch` share the Sharc header, `0x75` working-buffer read, addressed `0x73` stored read, 168-byte edit-buffer decode, `0x74` working send and `0x71` addressed send. The outbound tone member comes from the selected product. The patch manager translates bank-relative addresses independently of slot counts. Tones start at 0 and resume at 192 for slots 65–128. Amp Setups start at 64 and resume at 256 for slots beyond 64. FX Setups start at 128. The smaller profiles never reach the corresponding second spans. The shared store block finishes via `EndSendPatchBlock` and ACK/refusal handling.
- **Static differences.** `L6SharcTonePatchManager` uses zero-based tone PC for the three guitar XT products and a +1 PC offset for Bass, Flextone III and HD147. The latter two pause 100 ms after a complete read frame and skip waiting for the stored **read** block end. The separate send-side block completion path still waits for its receipt. Setup banks are outside tone PC selection. `L6SharcToneDevice.CheckConnectionStatus` compares the device ID and minimum firmware. `L6PODxtDevice` uses 3.00 for all three guitar models, `L6BassPODxtDevice` uses 1.04 and the two amplifier constructors supply zero. These are original admission thresholds. Approved Workbench firmware for additional models is **unverified**.
- **Static model and range evidence.** The guitar XT models share `L6PODxtParamMap` and `L6AX3ParamDefs`. `L6PODxtDevice.UpdateInstalledPacks` and `IsModelInstalled` apply the Metal Shop, Collector Classics, FX Junkie and Bass bits. The Bass and amplifier classes inherit the shared Sharc device rather than the XT pack-query override. The Bass pack on a guitar XT is therefore a separate catalog case from native Bass PODxt. Bass uses low/high mids, a dedicated bass microphone list, separate Bass dynamics and CC mappings including six EQ frequency/gain pairs, EQ pre/post and pedal minimum. The guitar XT branch chooses the bass microphone list for a bass cabinet. Bass combines delay and reverb in one selector. Flextone III and HD147 suppress the stomp and EQ editing blocks and use their own cab and loop controls. `L6SharcToneParamMap`, the product-specific `*ParamMap` classes and `L6SharcToneMIDITranscoder` are the references for selector units, discrete choices, minima/maxima, and CC conversion. Shared model IDs do not establish identical knob layouts or wire scaling.
- **Static catalog comparison.** Counts below come from the constructors' array entries, including sentinel entries where present. Overlap counts are distinct shared values with the guitar XT table and exclude no sentinels. They measure catalog reuse before pack filtering. The inherited wah getter provides one choice. Full per-control range and conversion equivalence outside the shared guitar XT branch is **unverified** and scoped in the work list.
- **Static editor and file behavior.** `L6SharcToneEditor` selects Live, Pro, Bass and amplifier layouts. Its shared tuner uses `L6SharcToneDevice.SetTunerMode`, `GetTunerNote` and `GetTunerDeviation`. Live models expose linked controls, while shared wire fields alone do not prove a physical guitar route. `L6ToneFileIFFMap.CreateContainer` shares IFF tone, setup, template, bundle and collection primitives. Target IDs, setup-bank availability, defaults, translations and raw-byte retention still need per-profile coverage. `L6SharcToneMIDITranscoder.DecodePatch` stamps the selected product on the patch.

| Static Sharc table | Amp | Cab | Stomp | Mod | Delay or Delay/Verb | Reverb | Wah |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | --- |
| Guitar XT | 107 | 47 | 31 | 24 | 14 | 15 | 8 |
| Bass XT, entries / shared values | 29 / 28 | 23 / 22 | 22 / 22 | 13 / 12 | 22 / 7 | 0 separate | 1 |
| Flextone III, entries / shared values | 32 / 32 | 16 / 15 | 0 exposed | 6 / 6 | 6 / 6 | 15 / 15 | 1 |
| HD147, entries / shared values | 32 / 32 | 16 / 15 | 0 exposed | 6 / 6 | 6 / 6 | 15 / 15 | 1 |

**Static range examples.** `L6SharcToneParamMap.GetAmpParamDef` assigns the same three positions to Mid/Treble/Presence on guitar XT and Low Mid/High Mid/Treble on Bass. The Bass mid knobs use normalized 0–1 storage. The three microphone branches in `GetCabParamDef` use product-specific choices. The Bass and Sharc amplifier definitions each index 0–3. `L6AX3ParamDefs.Init` and `L6AX3ParamFormats.Init` keep all six Bass EQ frequencies at 0–1 in storage and display them with distinct nine-point Hz tables. From band 1 through 6 the endpoints are 50–450, 20–660, 50–1010, 100–2500, 200–14200 and 500–3000 Hz. These are UI/table endpoints, and hardware quantization remains unverified. `L6ProductConstants.GetDeviceLocationFormat` displays tones as four letters per group, Amp Setups with their zero-based slot index and FX Setups starting at 1. This gives 32 tone groups for guitar XT, 16 for Bass and 9 for the Sharc amps.

**Static Rust boundary.** [Registry](../../src/app/registry.rs) and [discovery](../../src/device_probe.rs) name the Live USB product. The [PODxt family](../../crates/line6-devices/src/family/podxt/mod.rs) fixes 128/107/64 topology, Live member and buffer size. [Identity and procedures](../../crates/line6-devices/src/family/podxt/procedures.rs), [current read](../../crates/line6-devices/src/family/podxt/current_read.rs) and [transfer](../../crates/line6-devices/src/family/podxt/transfer.rs) have Live-specific comparisons or emitted member bytes. [Live backup](../../crates/line6-devices/src/family/podxt/backup.rs) and [store backup](../../crates/line6-devices/src/family/podxt/store_backup.rs) assume Live evidence and topology. [Tone files](../../src/families/podxt/file/tone.rs) check the Live target, and the [editor](../../src/families/podxt/editor/mod.rs) and [wire conversion](../../src/families/podxt/edit_buffer.rs) are Live-oriented. **Inferred reuse** includes generic session/transport plumbing, IFF chunks, UI components, history, selection and staging. Preserve the existing Live transcript while admitting a model only through its own profile and evidence. The [parameter table](../reference/podxt-live-parameter-table.md), [control matrix](../reference/podxt-live-control-matrix.md) and [parity audit](../original-parity-audit.md) are the Live comparison baseline.

**Guitar XT read (#484).** The Guitar XT constructor sets 128 tones, 107
amp setups and 64 FX setups. The zero-based FX range ends at index 63
(address 191). In `L6SharcTonePatchManager.TranslateAddr`, address 256 is
Amp Setup index 64. `RequestPatch` completes a current read on its dump and
waits for `03 72` on an addressed read. Workbench checks the selected
profile's member before accepting a dump. Synthetic transcripts cover
desktop XT and Pro reads, zero-based Program Change and installed-pack
queries. The pack mask is at byte 7. Physical pack replies, firmware
admission and native routes for XT and Pro remain unverified.

**Guitar XT write (#485).** `L6SharcToneMIDITranscoder.EncodePatch` uses
`03 74` for the working buffer and `03 71` for addressed writes. Both carry
the destination member. Amp Setup writes substitute the slot for CC 12.
`L6SharcTonePatchManager.EndSendPatchBlock` sends `03 72` once and waits
for the exact seven-byte, memberless `03 50` ACK or `03 51` flash refusal.
Synthetic XT and Pro transcripts cover pre-commit cancellation and rejection
of foreign dumps and Live-only linked Variax fields. Physical store behavior
and native writes for XT and Pro remain unverified.

**Guitar XT layout (#486).** `L6SharcToneEditor.SetupBottomPanel` puts
the Variax family picker, linked controls and Amp/Comp footswitch
assignment in the Live panel. The Workbench offline editor selects that
panel from the tone's preserved Guitar XT target. The shared file control
table applies the same availability to desktop and CLI file edits.
`L6SharcToneEditor.UpdateBlockToggles` places the Pro FX Loop at the end
of the chain. Its offline switch edits selector 786438 (system parameter
`0x200007`). `L6SharcToneMIDITranscoder.EncodeParamChange` maps it to
CC 107 at 0 or 127. Synthetic files pin the byte at body offset 139 and
refuse desktop and Live edits. The switch uses the resting states from the
[original artwork](../../assets/ui/SOURCES.md#podxt-stage-artwork-319).

### Vetta II

- **Static.** `L6VettaDevice` starts its own globals read and linked Variax discovery. Its `CheckConnectionStatus` simply reports connected after construction. That does not establish a firmware floor. The device map, identity discovery and actual per-model firmware handling need separate proof. `L6VettaPatchManager.RequestDevicePatch` addresses stored slots by bank × 64 + index and uses its own working request and reply handling. `SendDevicePatch` sends an edit buffer, waits for ACK, then requests the addressed save and waits for a second ACK. `L6VettaMIDITranscoder.DecodePatch` uses a nibble-packed long dump and extracts a 16-byte wire name. The generic product name limit says 32. The actual wire/file/UI name round trip is **unverified**. Neither Live's 168-byte decoder nor its store sequence applies.
- **Static.** `L6VettaParamMap` defines the Vetta amp/cab catalogs and model/route-specific parameter coders. The amp catalog array has 160 entries including associated numeric values, and the cab array has 28 entries. These are array sizes rather than counts of rendered choices. `L6VettaEditor` has Vetta-specific panels for the two amp paths, effects, globals, pedals and Variax. No XT pack transaction or separate Amp/FX Setup bank was identified. Vetta tuner parity is **unverified**. `L6VettaToneTranslation` is a conversion path, and the editor also has a SysEx load action. File compatibility needs Vetta-aware target and conversion checks. Factory-bank write eligibility, complete selector ranges, and VDI operations are **unverified**.
- **Inferred.** Reuse session, port identification/ownership, document/IFF, shared widgets and CLI logging. Introduce Vetta-specific device and editor behavior. A similarly named amp or file extension establishes no numeric or wire compatibility.

### POD 2.0, POD Pro and Flextone II

- **Static.** `L6POD2Device.CheckConnectionStatus` compares the current MIDI device ID and uses 1-second polling. No version floor appears there. The header uses the POD2 family byte. `L6POD2PatchManager.RequestDevicePatch` selects working or addressed forms with a 1-second wait. `L6POD2MIDITranscoder` decodes 71 packed bytes from 142 nibbles, uses 16-byte wire names and creates a POD 2.0-target patch for all three device classes. Its parameter CC path can split a value across two controllers. Stored and working writes have their own addressing and encoding. No Sharc block or installed-pack path was identified.
- **Static.** `L6POD2ParamMap` supplies its own lists of 32 amp, 16 cab, 9 FX and 2 reverb entries, counting the FX sentinel. It exposes per-model FX assignments, gate threshold scaling from −96 to 0 dB in reverse CC order, and split-controller delay time. Its delay feedback, amp knobs, and other controls use separate coders where required. `L6POD2Editor.OnTapTempo` merges back a working-buffer read after its delay. `OnTuner` is empty. No linked Variax panel or setup banks were found. Preserve original file-target normalization while keeping connected device identity distinct. Exact hardware acceptance for any version or model-specific routing remains **unverified**.
- **Inferred.** Reuse session/MIDI primitives, document/IFF, basic editor components and CLI logging. Implement the POD2 family codec and UI separately from Sharc. Pin original ranges and per-effect meanings before assigning common widget semantics.

## Lane packets

The JSON has one record per issue. Counts below are static constructor lengths. Native routes and writes stay unavailable until the owner decides how each model is tested.

### Sharc profile

Eight products share `F0 00 01 0C 03`. An edit dump is 168 bytes: opcode `0x74`, member `java_id & 0x7F`, then 160 bytes. An addressed send is 170 bytes: opcode `0x71`, member, 14-bit address, then the same 160 bytes. The original read matches length and `0x74` only. Workbench still refuses the wrong member. Guitar XT waits for `0x72` on read. Flextone III and HD147 pause 100 ms and do not. Every store waits up to 7 s for `0x50`, and `0x51` is the flash refusal. Guitar program changes are zero-based. Bass and the two amplifiers add 1. Only `L6PODxtDevice` queries packs. Live admission stays firmware 3.01. The Java guitar floor is 3.00 and does not replace it.

Cab, mod, delay and reverb arrays match between Flextone III and HD147, and both stomp lists are empty. Their amp lists differ. Bass delay is the combined Delay/Verb list, and its reverb list is empty. File targets are the Java ids at PINF+4. `import_editor_tone` currently retags PODxt and PODxt Pro to Live. Same-target round trips stop that.

### Vetta II

Header byte `0x03` is shared with Sharc and the opcodes are not. The edit reply is 1031 bytes, opcode `0x01`, 1024 nibbles. A stored reply is 1032 bytes, opcode `0x03`, address `bank × 64 + slot`. The upload is always opcode `0x01`. The save is a second message, opcode `0x0B`, after an ACK of opcode `0x14`. There is no Live `0x50` and no 168-byte decoder. Combo and Head keep their own ids. The 2.50 field is not read by `CheckConnectionStatus`. Globals are a 27-byte opcode `0x0D` reply and stay a follow-up. The amp catalog is 80 pairs. The cab list has 28 ids. Effect lists inside the constructor are still for the effect slice to tabulate.

### POD 2.0, POD Pro and Flextone II

The header is `F0 00 01 0C 01`. There is no block end and no ACK. A read waits 1 s. The working prefix is `01 01 00` and the stored prefix is `01 00 <slot> 00`, each followed by 142 nibbles (71 packed bytes). The decoder writes file target 768 for all three connected ids. Program changes are one-based, and program 37 calls an empty tuner. Tap tempo waits 100 ms and then reads the working buffer. Stores stay on the separate write follow-up. The gate maps −96..0 dB onto CC 127..0.

## Issue-sized work

Each row is a proposed independently reviewable delivery, sized for roughly 30–60 minutes. Split a row at its named boundaries if a first fixture shows more than one independent behavior change. Use generated fixtures and original method citations. Native routes and writes for additional models remain closed until separately approved. CLI twins, checked release and redacted logging apply to each new action.

| Order | Proposed issue | Acceptance criteria |
| --- | --- | --- |
| 1 | Sharc profile and identity data | Table-drive the eight explicit Sharc IDs, source minimums, banks and capability flags. Separate Java ID, member and USB ID. Keep Live 3.01 admission and reject wrong member and unapproved firmware before traffic. |
| 2 | Guitar XT file targets | Preserve exact XT/Pro/Live IFF target, version and unknown chunks on same-target round trips. Test invalid targets and an explicit translation boundary with no implicit retargeting. |
| 3 | Guitar XT member-aware read | Parameterize current and addressed reply matching and validate full bank bounds. Pin offline read, PC and pack-query transcripts for both added guitar members, with unchanged Live fixtures. |
| 4 | Guitar XT member-aware writes | Pin patch sends, staged stores, ACK/refusal and cancellation for XT and Pro. Negatively test Live-only linked fields and a wrong-member reply. Keep native writes closed. |
| 5 | PODxt desktop and Pro layouts | Match non-Live panel visibility. Add Pro loop controls with preserved destination and range/CC evidence, CLI twin and safe artwork with provenance. Pro loop may be its own follow-up after the desktop layout. |
| 6 | Sharc route admission per USB SKU | One issue each for PODxt, PODxt Pro and the three Bass XT SKUs. Record descriptor/identity/firmware evidence and supported OS endpoint pairing. Pin fake discovery, checked release, loss and wrong-device refusal. Deliver a read-only-first hardware card per SKU before any enable decision. |
| 7 | Bass amp, cab and EQ mappings | Compare Bass definitions and coders against the guitar matrix. Pin mid controls, mic choice, EQ count/ranges and pre/post with per-control vectors and boundary tests. Register only evidenced selectors. |
| 8 | Bass dynamics, effects and pedal mapping | Pin compressor and pedal differences, own effect lists and combined Delay/Verb behavior. Cover each layout and conversion range with fixtures. Deliver independent slices for dynamics/pedal and effects if needed. |
| 9 | Bass topology and files | Verify 64/29/64 and +1 PC, no guitar XT pack query, exact member framing and lossless Bass-target files with three independent product identities. Negative tests cover cross-device settings and guitar pack-vs-native Bass confusion. |
| 10 | Bass presentation and Live linked scope | Shared Bass layout first, then Pro loop and Live footswitch/panel follow-ups. Capture GUI/CLI visibility and transcript evidence per change. Document whether each linked operation is supported before proposing any Bass Live VDI card. |
| 11 | Flextone III and HD147 read/store policy | Use 36/32, +1 PC and stored read completion without the XT trailer wait. Pin send-side commit separately. Assert missing FX Setups and wrong model refusals. |
| 12 | Sharc amplifier catalogs and controls | Start with identical mod/delay/reverb/cab arrays and no stomp/EQ controls. Follow with one amp catalog/layout delta per model, including loop behavior and the HD147 compressor distinction. Test selector bounds and preserve file targets. |
| 13 | DIN MIDI route and Sharc amplifier profiles | Specify input/output pair identity and ownership behind shared OS adapters. Require fake cross-port/cross-model refusal, cancellation and checked release. Provide separate Flextone III and HD147 route/art evidence and read-only-first cards. |
| 14 | Vetta identity and read | Bind two explicit IDs. Decode synthetic long dumps, validate bank × 64 addressing and current/stored separation, and pin globals read in a follow-up. Establish firmware and factory-bank boundaries before writes. |
| 15 | Vetta live edit and store | Make one edit routing/CC-SysEx issue and one edit-buffer/second-ACK store issue. Tests cover both ACK timeouts, model-destination refusal and checked release. Preserve factory-bank protection until separately evidenced. |
| 16 | Vetta files and editor slices | Split dual amp/cab/routing, effects/pedals, and globals/linked Variax into separate issues. Pin catalog IDs, ranges, ordered operations, model/file IDs and exact round trips. Prove allowed conversion explicitly and use project-approved artwork with source records. |
| 17 | Vetta interface acceptance | Shared DIN adapter, distinct Combo/Head identity and route cards, and separately bounded VDI evidence. Confirm or record unknown firmware, tuner and setup exposure before changing availability. |
| 18 | POD2 identity, read and file normalization | Table-drive the three IDs, validate bounded nibble framing and 36-slot addressing. Keep connected identity distinct from POD 2.0-normalized tone files, and test same-source round trip and wrong-device refusal. |
| 19 | POD2 edit and store messages | Pin the single/split CC encoders, model-dependent FX coders, tap refresh order and checked release. Keep stores for the separate write issue. |
| 20 | POD2 editor | Match amp/cab and effect-dependent panel visibility and range fixtures. Include CLI twins and provenance-checked artwork. Track physical model admission separately. |

### Separate follow-up tickets

The shared rows above identify dependencies. File these follow-up tickets separately where a row covers multiple device paths or presentations.

| Depends on | Proposed issue | Acceptance criteria |
| --- | --- | --- |
| Guitar XT desktop layout | Guitar XT Pro loop | Use the Pro editor flag and record the emitted loop control and its range. Pin Pro positive and desktop/Live negative fixtures. |
| Bass layout | Bass PODxt Pro loop | Reuse the Pro control presentation once its Bass selector/encoding is independently pinned. Compare three Bass editor layouts with fake commands. |
| Bass layout | Bass PODxt Live footswitch and linked controls | Pin footswitch state and the controls present in the Live Bass layout. Register the CLI twins. Keep linked transport separate from the editor profile until evidenced. |
| Sharc amplifier common controls | Flextone III amp list and layout | Match all 32 choices and their order, retain compressor presentation and ship only required sourced art. |
| Sharc amplifier common controls | HD147 amp list and layout | Match its own 32 choices, pair with the common cab/effects tables and verify the compressor omission. |
| Vetta identity/read | Vetta globals read | Pin a separate globals request, valid and malformed replies, timeout and cleanup without issuing a store. |
| Vetta identity/read | Vetta live parameter routing | Pin CC and SysEx dispatch for both amp paths, without a slot-store request. |
| Vetta live routing | Vetta stored write transaction | Preserve edit-buffer upload, first ACK, addressed save and second ACK. Fake either failure, checked release and no subsequent write. |
| Vetta codec | Vetta IFF, conversion and SysEx import | Test Combo/Head identity retention, same-target IFF round trips, explicit translation and malformed dumps. |
| Vetta codec | Vetta dual amp and cab presentation | Pin path selection, separate values and control ranges per visible selector. Register CLI twins and evidence for used artwork. |
| Vetta amp presentation | Vetta effects and pedals | Fixture model and route choices, per-model control ranges and pedal assignments in both front ends. |
| Vetta globals and interface | Vetta Variax editor behavior | Pin the disconnected and linked panel conditions, discover the linked identity and identify allowed operations from the original. Leave VDI control closed pending a separate card. |
| POD2 read and live mapping | POD2 working and stored writes | Pin the two distinct destinations and all encoded bytes, cancellation and cleanup. Reject an identity mismatch before attempting either write. |
| Shared MIDI pairing | POD2 hardware cards | File independent POD 2.0, POD Pro and Flextone II cards with the specific port pair, reported identity and firmware, the bounded read sequence and rebind/release evidence. |

## Admission order

**Inferred implementation order.** Keep PODxt Live as the regression baseline. Add PODxt then PODxt Pro after the common XT transport and file work and the two layout deltas. Add Bass PODxt, Bass PODxt Pro and Bass PODxt Live after shared Bass behavior, with separate loop and linked-control acceptance. Follow with Flextone III and HD147 on the bounded MIDI route and their smaller Sharc profiles. Vetta II Combo and Head share one new implementation, while POD 2.0, POD Pro and Flextone II share another. Vetta and POD2 can progress independently after the MIDI pairing work. Each model needs its own identity/firmware evidence, UI assets or explicit shared-art decision, offline transcript and file tests, and a separately approved hardware card before joining supported devices.
