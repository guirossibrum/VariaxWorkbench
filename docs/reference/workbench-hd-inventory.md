# Workbench HD 2.15 inventory

Static inventory for [#472](https://github.com/guirossibrum/VariaxWorkbench/issues/472),
the first step of Workbench HD [#31](https://github.com/guirossibrum/VariaxWorkbench/issues/31).
The companion firmware audit is
[#473](https://github.com/guirossibrum/VariaxWorkbench/issues/473).

This document records what Workbench HD 2.15 identifies, which messages it
builds, and which pictures exist locally. It does not implement a device
path, and it does not authorize one. USB, drivers, and OS integration may
differ from the original under the 1.0 parity rule. Firmware 2.23 is the
audit target named by #473. It is not a constant in this application.

## How to read a claim

Every claim is one of three kinds:

- **Static.** A symbol, address, constant, resource string, file hash, or
  directory count recovered from the local packages or from a decompile
  index. Mac call chains below use Mach-O symbols and VM addresses. The
  Windows executable is stripped, so this inventory does not assign Windows
  addresses except where an existing document already did.
- **Inferred.** A grouping or meaning that follows from those facts but is
  not spelled out by the binary. Examples are "TNG is POD X3", "download
  means the receive commands", and any comparison with Workbench 1.75.
- **Unverified.** A physical result, a decoded display string, a payload
  layout, or a host port name that this pass did not recover. Open questions
  for #473 are unverified on purpose.

Decompiled code, disassembly, and vendor files stay in the local `analysis/`
and `vendor/` trees. They are not part of this commit.

## Sources

| Source | Static identity |
| --- | --- |
| macOS `Workbench HD` executable | SHA-256 `531bbcf1a187afe4243c9e48af491acb64841f3986383bb099c69fd9a0be1fe8`, image base `0x100000000`. Ghidra 12.2 index: 7,513 functions, 6,388 with a body, 1,125 external. |
| Windows `Workbench HD.exe` | SHA-256 `be268d1a7e22ce792e9055152a81bb013edd8047fb87c2236dd4bce057f8a3cd`. Ghidra 12.2 index: 6,056 entries, 5,589 with a body, 466 external, 1 failed. |
| Bundle facts and file types | Cited from [Line 6 cross-product evidence](../research/line6-cross-product-evidence.md): bundle `com.line6.workbenchhd`, version 2.15, macOS 10.8 minimum. Preset `.whd` / `6WHD`, bundle `.bun` / `6WHB`, bank `.bnk` / `6WHK`. |
| Compatibility gate and `ALTT` | Cited from [Workbench HD static loader evidence](../research/workbench-hd-static-loader-evidence.md). |
| Workbench 1.75 comparison | Variax rows V02–V12 and the shared file rows in [original parity history](original-parity-history.md). The living summary stays in the [original parity audit](../original-parity-audit.md). The comparison column is inferred from those documented sequences. |

The Mac decompiler headers are the call-chain source. A dump filename can
disagree with the symbol in its header. This inventory uses the header
symbol. `WB2GuitarComm::MIDIEventCallback` is `0x100013c7e`.
`WB2GuitarComm::SysExCallback` is `0x100013676`.

## Devices and routes

The issue names 11 products. The binary does not give each product its own
USB identity. Four POD HD boxes are USB hosts. Three Helix models collapse
to one port-name test. James Tyler Variax, Variax Standard, and Variax
Shuriken are model-byte labels on one MIDI product, `0x70005`. The Variax
USB Interface is the direct host, not a guitar.

A guitar is accepted only when a detected MIDI product ID is exactly
`0x70005` (`WB2GuitarComm::SetCurrentGuitar`, `0x10001326c`). The device-id
byte stored at `WB2GuitarComm+0x62` is then `0x05`, and the SysEx filter id
is `0x7007F`. If detection succeeds and no detected entry is `0x70005`, the
identity messages are not sent and the device-id byte becomes `0x7F`.
**Static.**

### The 11 products

| Product | Identification | Route to the guitar | Firmware check |
| --- | --- | --- | --- |
| POD HD500 | USB PID `0x414D` maps to MIDI product `0x140002`. Name symbol `kPOD_HD500Enc`. **Static.** Decoded spelling unverified. | VDI host. The port-pair name is searched for the case-sensitive substring `POD HD` (`SetCurrentGuitar`). A match sets flag byte `+0x60`. The guitar behind it must still answer as `0x70005`. **Static** for the flag. That a POD HD500 port name contains those letters is **inferred**. | If the port name contains `POD HD`, the detected guitar `L6Version` must be at least `0x0200006A`, or detection status 4 / `EHDU`. **Static.** The localized words "2.01" are the string resource, not a decoded formatter. **Static** string, **unverified** packing. |
| POD HD Pro | USB PID `0x4157` maps to MIDI product `0x140004`. Name symbol `kPOD_HD_ProEnc`. **Static.** | Same `POD HD` flag and `0x70005` guitar test. **Static** flag, **inferred** port-name contents. | Same `0x0200006A` floor when the name contains `POD HD`. **Static.** |
| POD HD500X | USB PID `0x4159` maps to MIDI product `0x140005`. Name symbol `kPOD_HD500XEnc`. **Static.** | Same `POD HD` path. **Inferred** that the product name contains `POD HD`. | Same floor. **Static** comparison, **inferred** that this host's port name hits it. |
| POD HD Pro X | USB PID `0x415A` maps to MIDI product `0x140006`. Name symbol `kPOD_HD_Pro_XEnc`. **Static.** | Same `POD HD` path. **Inferred** port-name contents. | Same floor. **Static** comparison, **inferred** name hit. |
| Helix | No USB PID and no MIDI product id. `SetCurrentGuitar` calls `FindNoCase` for `Helix` and sets flag byte `+0x61`. **Static.** | OS MIDI port whose name contains `Helix`. The guitar must still be `0x70005`. Program change and incoming channel voice use status `0xCF` / `0xBF` instead of `0xC0` / `0xBn`. **Static.** Whether a Helix port is named that way is **unverified**. | The `POD HD` version floor is not applied by the Helix flag. **Static.** A Helix port whose name also contains `POD HD` would take both flags. **Static** control flow, **unverified** for a real port. |
| Helix LT | No separate PID, product id, or string. **Static** absence in the tables that were read. | Same `Helix` substring. Separate behavior for LT is **unverified**. | No LT-specific check. **Static** absence. |
| Helix Rack | No separate PID, product id, or string. **Static** absence. | Same `Helix` substring. Separate behavior for Rack is **unverified**. | No Rack-specific check. **Static** absence. |
| James Tyler Variax | MIDI product `0x70005`, name symbol `kVariax_TylerEnc`. **Static.** Decoded spelling unverified. Model byte from the `0x18` reply, shown by Device Info (`0x10003b7ae`): 1 appends ` (JTV-69)`, 2 appends ` (JTV-89)`, 4 appends ` (JTV-89F)`, and the default arm, including 0 and 3, appends ` (JTV-59)`. **Static.** | The guitar. It is reached through whichever host supplied the MIDI port. **Static** product test. | Family mask `0x7F0000 == 0x70000`, then exact id `0x70005`, else status 3 / `EICG`. `L6Version` at the detected entry `+8` must be at least `0x01990070`, else status 2 / `EICV`. **Static.** See the loader evidence. Human "2.00" is the localized string. Packing is **unverified**. |
| Variax Standard | Same product `0x70005`. Model byte 5 replaces the name with `Variax Standard` in Device Info and `Variax Std` in `BackupGuitarPresets` (`0x100033936`). **Static.** | Same guitar route as James Tyler Variax. **Static.** | Same `0x70005` and version tests. The model byte is not part of the gate. **Static.** |
| Variax Shuriken | Same product `0x70005`. Model byte 6 is `Shuriken Variax SR270`. Model byte 7 is `Shuriken Variax SR250`. **Static.** Bytes 6 and 7 also select `altTuningKnobNamesShuriken` (`0x10000824a`). Bytes 2 and 4 select `altTuningKnobNamesJtv89`. **Static.** The knob-name strings themselves were not decoded. **Unverified** spelling. | Same guitar route. **Static.** | Same gate. Shuriken does not have its own product id. **Static.** |
| Variax USB Interface | Constructor watch list (`L6DeviceManagerMac`, `0x10004e3c0`) uses USB VID `0x0E41` and PID `0x534D`. `USBID_To_MIDIID` (`0x10003ed90`) maps `0x534D` to MIDI id `0x700001`. `GetMIDIDeviceName` (`0x10006c32a`) returns `kDevName_SeaMonkey` for `0x700001`. **Static.** | Direct host. The `POD HD` and `Helix` flags stay clear when the port name contains neither substring, so long SysEx is one send and program change stays `0xC0`. **Static** for the flag tests. That this interface's port name contains neither substring is **inferred**. | The guitar version checks still apply to the `0x70005` entry. The interface has its own firmware strings in the UI resources. This pass did not recover an interface firmware compare. **Unverified.** |

`EVUI` tells the user to use the Variax USB Interface when detect event
`0x2A` carries `0x80000005`. The producer of that code was not found. The
result-to-string map is **static** and is already recorded in the loader
evidence. The condition that raises `0x80000005` for a missing interface is
**unverified**.

### How a connection is opened

`WB2GuitarComm::DetectGuitars` (`0x100013128`) posts thread message 1000.
`OnDetectGuitars` (`0x1000159fa`) clears connections, sleeps 1000 ms, scans
the USB MIDI system for 500 ms, scans the OS MIDI system for 500 ms, sleeps
500 ms, and on status 1 calls `SetCurrentGuitar(0)`. **Static.** The Mac
scan is CoreMIDI. A Windows WINMM equivalent is **inferred** from the
Windows import set and was not symbol-matched.

`SetCurrentGuitar` closes the previous ports, applies the `POD HD` and
`Helix` flags, then `DetectConnectedDevices` for 500 ms. On a `0x70005`
hit it sends two SysEx messages through `SendSysexMessage` with a 500 ms
send timeout, not through the chunking `SendMIDI` path:

| Order | Bytes | Wait |
| --- | --- | --- |
| 1 | `F0 00 01 0C 07 <device-id> 2A 01 F7` | Send timeout 500 ms. No separate reply wait. **Static.** |
| 2 | `F0 00 01 0C 07 <device-id> 18 00 00 F7` | Send timeout 500 ms, then `Wait` 5000 ms on `JTVDetectCallback`. **Static.** |

`<device-id>` is `0x05` on the success path. **Static.**
`JTVDetectCallback` (`0x100013d92`) stores the low byte of its fourth
parameter at `GuitarComm+0x218` and the success path copies that byte into
the connection record at `+0x18`. **Static.** That byte is the model byte
used by Device Info. **Inferred** from the later switch on the value Device
Info reads. What opcode `0x18` returns for each physical model is
**unverified** and is a #473 question.

After the wait, the code registers `SysExCallback` and `MIDIEventCallback`.
**Static.**

### Routing differences that change bytes on the wire

`WB2GuitarComm::SendMIDI` (`0x1000142ba`) sends one `SendSysexMessage` with
timeout 2000 ms when both host flags are clear, and also when the message
is shorter than `0x201` bytes. When either host flag is set and the message
is at least `0x201` bytes, it slices at `0x200` bytes, sleeps 5 ms after
each successful slice, and uses the same 2000 ms timeout per slice.
**Static.** Direct Variax USB Interface traffic takes the one-shot side
when the flags are clear. POD HD and Helix take the sliced side for long
messages. **Static** given the flags.

`ChangePreset` (`0x100013dac`) sends one MIDI event, program
`(bank * 5 + preset) & 0x7F`, status `0xC0`, or status `0xCF` when the
Helix flag is set, then sleeps 500 ms. **Static.**

`MIDIEventCallback` accepts channel voice as follows. **Static.**

- Helix flag clear: control-change status nibble `0xB0` on any channel, and
  program-change status nibble `0xC0`.
- Helix flag set: only status bytes `0xBF` and `0xCF`.
- Tone position is controller `0x4F`. The value is divided by 127 and
  delivered as parameter fourcc `0x424F4459` (`BODY`), index 5, unless
  `ignoreToneKnobFlag` is set.
- While a transfer record is outstanding, an incoming program change is
  stored and not applied. Handling a program change sets
  `ignoreToneKnobFlag`.

The `0x0200006A` constant is also the read-path split in `RequestPreset`
and `RequestEditBuffer`, described with those actions. Applying the
localized "2.01" words to that compare is **inferred**. The loader evidence
already says the packed `L6Version` encoding was not recovered.

### USB products registered beyond the 11

These are watched or named and are not in the issue's list of 11. They are
here so a later pass does not treat the 11 as the only watch list.
**Static** for each mapping that names an address.

`L6DeviceManagerMac::InitCallbacks` (`0x10004e790`) calls
`RegisterForVariaxInterface` for `18000` (`0x4650`), `0x4642`, `0x414B`,
`0x414C`, `0x414D`, `0x4157`, `0x4159`, and `0x415A`. The last four are the
POD HD hosts above.

`GetAudioMIDIUSBName` (`0x10006aba4`) maps, among the cases read:

| USB PID | MIDI product | Name symbol |
| --- | --- | --- |
| `0x4650` | `0x3000A` | PODxt Live family symbol. **Static** id. Display spelling **unverified**. |
| `0x4642` | `0x3000B` | Bass PODxt Live family symbol. **Static** id. |
| `0x414B` | `0xC0001` | `kDevName_TNGLive`. **Static.** Reading TNG as POD X3 is **inferred** from the symbol plus the Pilot's Guide host list in the cross-product evidence. |
| `0x414C` | `0xC0002` | `kDevName_TNGPro`. **Static** symbol. POD X3 Pro is **inferred**. |
| `0x4250` | `0x30006` | Bass PODxt. **Static** id from this function. |
| `0x4252` | `0x30007` | Bass PODxt Pro. **Static** id from this function. |

The constructor watch list also contains `0x5044`, `0x5050`, `0x4250`, and
`0x4252` beside `0x534D`. **Static.** `USBID_To_MIDIID` uses jump tables
for some PID ranges. Those tables were not expanded. **Unverified** for
PIDs not listed above.

`GetMIDIDeviceName` also has POD HD300 `0x140000`, POD HD400 `0x140001`,
and a generic POD HD `0x140003` (`0x4156` in `GetAudioMIDIUSBName`). Those
names are **static**. They are not in the `RegisterForVariaxInterface` list
that was read.

Whether a non-HD host can pass the `0x70005` guitar test is **unverified**.
The guitar test does not look at the host product id. It looks at the
detected guitar id and, for the higher floor, at the port-pair name.

## Message envelope and builders

Manufacturer bytes are `00 01 0C`. The family byte is `0x07`. The next byte
is the device id. The next byte is the opcode. Messages end in `F7`.
**Static** from the builders below. Several builders store the first four
bytes as the little-endian word `0x0C0100F0`, which is `F0 00 01 0C`.
**Static.**

| Opcode | Builder | What was recovered | Label |
| --- | --- | --- | --- |
| `0x2A` | `SetCurrentGuitar` | 9 bytes, payload `01`. Send timeout 500 ms. | **Static.** Setup role is **inferred** from the call site. |
| `0x18` | `SetCurrentGuitar` | 10 bytes, two zero payload bytes. Wait 5000 ms. | **Static.** Model-query role is **inferred**. |
| `0x43` | `SendPreset` `0x1000143e6`, `SendEditBuffer` `0x100014138` | One message. `SendPreset` nibbleizes a size divided by 6 and a zero word, then calls `WB2Preset::ToSysEx` (`0x100021584`) at offset `0x0C`. Length is the SysEx size plus `0x14`. The version split is not in `SendPreset`. | **Static** for opcode and call. Payload layout **unverified**. |
| `0x44` | `RequestPreset` `0x100014bf6` when guitar version `< 0x0200006A` | 9 bytes. Program `(bank * 5 + preset) & 0x7F`. Reply buffer `0x1998`. | **Static.** |
| `0x44` | `RequestEditBuffer` `0x10001502a` on the same version test | 9 bytes. Program byte `0x7F`. Reply buffer `0x1998`. | **Static.** `0x7F` as "current buffer" is **inferred** from the fixed byte and the function name. |
| `0x44` | `RequestPresetForModels` `0x100014f02` | Opcode `0x44` is stored. The rest of the builder was not transcribed. | **Static** opcode only. |
| `0x21` | `RequestPreset` and `RequestEditBuffer` when version `>= 0x0200006A` | Several 21-byte (`0x15`) messages. Nibbleized word ranges. `RequestEditBuffer` queues 4 messages, window total `0x444`, per-chunk `0x111` except the remainder. Reply buffer `0x1998`. | **Static** counts. Word size and byte layout **unverified**. |
| `0x54` | `SetGlobalStringLevels` `0x100015566` | 44 bytes (`0x2C`). Six nibbleized words. A word that memcmp's equal to zero is replaced with the six bytes `0F 0F 0F 0F 0F 07`. | **Static.** |
| `0x57` | `GetGlobalStringLevels` `0x1000156b0` | 8 bytes, no payload. Wait 5000 ms. | **Static.** |
| `0x56` | `WriteGlobalStringLevels` `0x1000157bc` | 8 bytes, no payload. | **Static.** |
| `0x3D` | `SendAltTuning` `0x1000152f6` | Allocates `0x51` bytes. Opcode `0x3D`. Index byte is `(index + 1) & 0x7F`. | **Static.** Field layout **unverified**. |
| `0x1B` | `RequestAltTuning` `0x100015432` | 9-byte request. Index `(index + 1) & 0x7F`. Reply allocation `0x48` at the transfer object; the callback copies `0x48` from a `0x51`-byte reply. | **Static.** |
| `0x61` | `OnProcessXfers` `0x100015adc`, state value 1 once progress is 100 | 9 bytes. Program `(bank * 5 + slot) & 0x7F`. Wait 5000 ms, then `GetPresetChecksum`. | **Static** for this state. Calling it a store is **inferred**. The checksum opcode was not opened. **Unverified.** |
| variable | `SendParam` `0x100013e2a` | Opcode byte is computed. Sleeps 500 ms after a send. Two send sites. | **Static** sleep. Opcode per parameter **unverified**. |
| variable | `SendAltTunings`, `SendStringLevels`, `SendPitchFXPitch`, `SendPitchFXMix` | Opcode byte is computed per preset. Bodies were not transcribed past the trace call. | **Unverified** opcode. |

`SysExCallback` (`0x100013676`) compares the opcode argument with `0x57`,
`0x1B`, `0x21`, `0x3D`, `0x45`, `0x66`, and `0x71`. **Static** as
comparisons present in that function. This is not a claim that the function
has no other opcode. Lengths that were read:

- `0x57` requires length `0x2C` and copies `0x2C`.
- `0x1B` requires length `0x51`, and on a full copy memcpys `0x48` bytes
  from offset 8.
- `0x45` requires length `0x19A1`, and then memcpys `0x1998` bytes from
  offset 8.
- `0x21`, `0x3D`, `0x66`, and `0x71` have further branches. Their payload
  layouts were not transcribed. **Unverified.**

`PingGuitar` (`0x1000130a4`) redetects the current device for 250 ms
(`0xFA`). It sends no SysEx. On failure, and when its flag is true, it
clears connections and calls a vtable slot. **Static.**

`SleepMode` is invoked from app event `0x2E` and was not opened.
**Unverified** messages.

Opcodes `0x3B`, `0x3C`, `0x4C`, `0x6C`, and `0x6D` were not among the
builders or the callback comparisons read for this inventory. That is an
absence in the functions opened here, not a whole-binary search.
**Unverified** as a claim that the executable never sends them.

Numeric overlap with Workbench 1.75 opcodes (`0x43`, `0x44`, `0x54`,
`0x56`, `0x57`, `0x61`, `0x71`) is **inferred** as a hint only. Payload
equality is **unverified** and belongs to #473.

## User actions

Menu commands enter as L6 event type 1. `WB2App::DoMenuCommand`
(`0x100005470`) only posts that event. `WB2AppController::OnL6Event`
(`0x100037356`) dispatches the command id. Transfer commands are handled
by `WB2PresetPanelController::OnL6Event` (`0x10003328a`), not by the app
controller. **Static.**

English menu titles below are readable strings in
`English.lproj/MainMenu.nib`. **Static** strings. Which title belongs to
which command id is **inferred** from the handler name and from
receive-versus-send, except where the handler name is itself the action
(`OnHelp`, `OnUndo`, `OnFileOpen`, and the other names in the table).

`WB2App::QueryMenuItemState` (`0x100005500`) enables commands 300 and 301
when connected, not transferring, and the preset list has a selection. It
enables commands 302 (`0x12E`) and 303 (`0x12F`) when connected and not
transferring. **Static.**

There is no menu title Follow, Sync, Write, or Read in the English nib
strings that were recovered. Follow is the incoming controller `0x4F` path.
The methods named `SyncPresets`, `SyncToEditBuffer`, and `CommitPresets`
are transfer helpers, not the Workbench 1.75 librarian Sync command.
**Static** for the missing titles and the method names.

Rows use the parity-audit shape: id, original call chain and messages,
notes. The last column compares the action with Variax Workbench 1.75 as
documented in the [parity history](original-parity-history.md). **Inferred.**

| ID and action | Workbench HD 2.15 call chain and messages | Notes | Versus 1.75 |
| --- | --- | --- | --- |
| H01. Detect and identify | Event `0x2B`, if not connected, calls `DetectGuitars`. `OnDetectGuitars` scans USB MIDI, then OS MIDI, then `SetCurrentGuitar`. Identity messages `0x2A` and `0x18` as above. Failure event `0x2A` maps `0x80000005` to `EVUI`, `0x8000900D` to `EICG`, `0x80009012` to `EHDU`, and `0x80009011` to `EICV`. | The widget that posts `0x2B` was not tied to a control in this pass. Device Info has a Rescan button. **Unverified** that Rescan is event `0x2B`. | **Different.** 1.75 identifies the 300/600 family. HD requires product `0x70005` and a packed version floor, and it adds a POD HD floor. |
| H02. Choose the current guitar and host flags | `SetCurrentGuitar` sets `POD HD` and `Helix` from the port-pair name, then requires `0x70005`. | Both flags can be set together. **Static.** | **Different.** Host chunking and Helix status bytes have no 1.75 counterpart in the parity history. |
| H03. Ping | Event `0x2C` calls `PingGuitar(true)`. Redetect 250 ms. No SysEx. | Caller of event `0x2C` was not opened. **Unverified.** | **Different.** Not a 1.75 editor action in the parity history. |
| H04. Sleep | Event `0x2E` calls `SleepMode` with the event parameter. | Body not opened. **Unverified.** | **Different.** Not a 1.75 row. |
| H05. Select a preset on the guitar | `ChangePreset`: program `(bank * 5 + slot) & 0x7F`, status `0xC0` or Helix `0xCF`, then sleep 500 ms. Incoming program changes use the same split of program by 5 in `MIDIEventCallback`. | 12 banks and 5 slots are the loops in receive and send. **Static.** | **Similar** for an ordinary program change and a short wait. **Different** when the Helix flag forces status `0xCF`. 1.75 tone follow is CC 79, not this program change. |
| H06. Tone follow | Incoming controller `0x4F` updates `BODY` parameter 5 as `value / 127`, unless a transfer or a just-handled program change is ignoring the knob. | Outgoing tone was not found as a fixed CC `0x4F` store. `SendParam` sleeps 500 ms and computes its opcode. **Unverified** outgoing tone message. | **Similar** intent to V02 tone follow. **Different** controller: 1.75 uses CC 79. Helix accepts only status `0xBF`. |
| H07. Body, pickup, wiring, tone, and other on-screen edits | `wb2.xml` labels neck through bridge, pickup, wiring, polarity, position, angle, level, volume, tone resistance, capacitance, knob position, save-with-preset, preset volume, and magnetics blend. Live sends go through `SendParam` and the per-group generators `ToSysEx`, `ParamToSysEx`, `GeneratePickupModelSysEx`, `GenerateBodyElecParamsSysEx`, and `GenerateGenericParamSysEx`. | Generator opcodes were not each opened. **Unverified** per-control message. No `0x3B` difference opcode was found in the builders read here. | **Similar** user controls to V03. **Different** messages: 1.75 uses `0x3B` or a full `0x43`, and CC 79 for tone position. HD's outgoing form is unverified. |
| H08. Send edit buffer | `SendEditBuffer`: one opcode `0x43` message, then `ToSysEx`. | No 100 ms gap and no following `0x61` inside this function. **Static** for this function. | **Similar** in using one `0x43` for a full buffer. **Different** from V04's get path, which is two `0x3C` reads. |
| H09. Request edit buffer | `RequestEditBuffer`: one `0x44` with program `0x7F` when version `< 0x0200006A`; otherwise four opcode `0x21` chunks. Reply buffer `0x1998`. | Version constant matches the POD HD floor. **Static** compare. Equating it with "2.01" is **inferred**. | **Different.** 1.75 requests two 32-word `0x3C` blocks. The chunked `0x21` read has no 1.75 row. |
| H10. Download selected presets | Command 300. Menu title `Download From Variax` (**inferred** binding). `DoReceivePresets(selected=true)` collects the selection and calls `WB2GuitarData::SyncPresets`. Failure shows `EPLD`. | Each preset read uses H09's version split. **Inferred** until `SyncPresets` is transcribed. The function was not opened. | **Different** procedure from V05 Read and V07 bank refresh. **Similar** only as "read stored presets into the editor". 1.75 uses program change plus two `0x3C` blocks and a `0x6D` name. |
| H11. Download all | Command 302 (`0x12E`). Menu title `Download All From Variax` (**inferred**). `DoReceivePresets(false)` appends 12 banks of 5 slots, then `SyncPresets`. A successful detect event `0x2A` also calls `DoReceivePresets(false, true)` when no progress dialog is up, and event `0x20` can call `BackupGuitarPresets(true)`. | 60 slots. **Static** loop. The second boolean's effect inside `SyncPresets` was not opened. **Unverified.** | **Similar** library shape to the 1.75 12 by user-preset banks, with 5 slots made explicit. **Different** messages and no bank-name request in the functions opened here. |
| H12. Upload selected presets | Command 301 (`0x12D`). Menu title `Upload To Variax` (**inferred**). `DoSendPresets(true)` uses the selection and `CommitPresets` (`0x10000d038`). Failure shows `EPSV`. | `CommitPresets` posts event `0x1B` with a count. The per-preset send is the transfer state machine, including `0x43` and the `0x61` step in H13. **Inferred** composition. | **Different** from V05, which is `0x43`, 100 ms, `0x61`, one wait for `0x71`, with a DSP `0x4C` bracket. The `0x61` byte recurs. The surrounding procedure does not. |
| H13. Upload all | Command 303 (`0x12F`). Menu title `Upload All To Variax` (**inferred**). `DoSendPresets(false)` calls `BackupGuitarPresets(false)` first, appends 12 by 5, then `CommitPresets`. | `OnProcessXfers` state 1 sends `0x61` and waits 5000 ms, then asks for a checksum. **Static** for that state. `0x71` is a callback compare, not a wait inside `SendPreset`. **Static.** | **Different** procedure. **Similar** only at the level of "write the library back". |
| H14. Progress and transfer errors | Events `0x1B` and `0x1E` open `ProgressDlg.xml` (`Downloading...`, `2 of 60`, Cancel). Error fourcc `EPSV` on the save side and `EPLD` on the load side. Event `0x22` is `EEBW`. | Cancel's effect on the state machine was not opened. **Unverified.** | **Different** dialog. 1.75 Sync is a librarian task, not this progress pair. |
| H15. Global String Levels | Command 205 (`0xCD`), title `Global String Levels...`. `OnGlobalStringLevels` loads `StringLevelDlg.xml` (OK, Cancel, Lo E through Hi E). Init calls `GetGlobalStringLevels` (`0x57`, wait 5000 ms). A slider calls `SetGlobalStringLevels` (`0x54`, 44 bytes). Cancel sends `SetGlobalStringLevels` again from the saved floats (`0x10003ca42`). OK calls `WriteGlobalStringLevels` (`0x56`, 8 bytes). OK failure fourcc `ESLS`. Event `0x0E` failure fourcc `ESLG`. | Widget ids that adjust levels are the six ids `str1` through `str6`. **Static** (`0x10003ca86`). | **Similar.** V08 is `0x57` read, `0x54` update, `0x56` store. The envelope, the 44-byte layout, the zero-word sentinel, and the 5000 ms wait are HD facts and are not the 1.75 encoding. Payload match is **unverified**. |
| H16. Alternate tunings | `AltTuningDlg.xml`: Guitar Alt Tuning Presets, User Alt Tuning Presets, rename, delete, copy arrows, Close. `SendAltTuning` is opcode `0x3D`, 81-byte allocation. `RequestAltTuning` is opcode `0x1B`. Save failure event `0x25` uses fourcc `EASV`. Load failure event `0x28` uses fourcc `EALD`. | Local list behavior is **static** in `OnCopyGuitarTuningToUser`, `OnDeleteUserTuning`, `OnRenameUserTuning`, and `DoUserAltTuningRename`: selected guitar rows append in list order, selected user rows are deleted, and a changed user name is checked against existing names. `XGListBoxWidget::GetSelectedItems` walks rows in order. Device-bound button-to-builder mappings remain **unverified** here. Shuriken and JTV-89 knob-name tables are selected from the model byte. Strings not decoded. | **Different.** 1.75 tuning edits are V03 parameter changes and V09 managed tuning presets, not this `0x3D` / `0x1B` pair. |
| H17. Pitch FX | `PitchFXDlg.xml`: Rename, Delete, Close. `SendPitchFXPitch` and `SendPitchFXMix` compute an opcode. `wb2.xml` has Pitch, Cents, and Mix columns. | Opcode bytes **unverified**. | **Different.** No Pitch FX row in the parity history. |
| H18. Tuning display on the main window | `wb2.xml` shows strings E A D G B E with a displayed `+12` on one row, Preset, Save, Manage. The cross-product evidence records slot `i` to `ALTT` index `i + 1`, display labels high E through low E, and a displayed range of −12..+12. Units are unverified there. | `ALTT` definitions are the compiled table `AltTuningParamDefs` (`0x10014b0c0`), not a chunk in `WB2Base.ast`. **Static**, loader evidence. | **Similar** intent to 1.75 per-string tuning offsets. **Different** file record (`LIST/TUNE`) and unverified musical unit. |
| H19. Open, save, and recent files | Commands: 100 `OnFileOpen`, 101 (`0x65`) `OnFileSaveAs`, 102 `OnOpenBank`, 103 `OnSaveBankAs`, 104 `OnOpenBundle`, 105 `OnSaveBundleAs`, 106 clears the recent list, 107 `OnOpenPresetFolder`, 1000–1009 `OnMRUFile`. Nib titles include `Open Bank...`, `Save Bank As...`, `Open Bundle...`, `Save Bundle As...`, `Open Recent`, `Clear Menu`, `Open Preset Folder`. Two earlier items are only partial plist fragments (`t &Qo`, `s &Qs`). | Binding those fragments to Open and Save is **inferred**. File IO has no device message. **Inferred** from the handler names. Event 2 is `LoadFile`. **Static.** | **Different** containers (`.whd`, `.bnk`, `.bun` / `WB2P`, `WB2K`, `WB2B`) from 1.75 `.vwb` bundles. **Similar** only as local open and save. |
| H20. Copy, paste, revert, undo, redo, select all | Commands 203 `OnCopyPreset`, 204 `OnPastePreset`, 200 `OnRevert`, 201 `OnUndo`, 202 `OnRedo`. Nib: `Paste Preset`, `Copy Preset`, `Revert to Original`, `Undo`, `Redo`, `Select All`. Preset-panel command `0xCE` calls `WB2PresetList2::SelectAll`. | Copy and paste device behavior was not opened. **Unverified** whether paste sends `0x43`. Select All is a list operation in the handler that was read. **Static.** | **Different** for undo and redo: the parity history has no undo row. **Similar** intent to S04 copy/paste, with the send **unverified**. |
| H21. Help and About | Command 400 `OnHelp`, 401 `OnOnlineHelp`, command 1 `OnAbout`. Nib: `%@ Help`, `Online Help`, `About %@`. About box labels include `Version X.x`, `© 2013 Line 6, Inc.`, Credits, Close. Local help opens the bundled PDF. English Windows manual is 831,209 bytes. Failure strings ask for a PDF reader. **Static** labels. The reader-failure string is the language file cited by the loader evidence. | Online Help's URL was not opened. **Unverified.** The manual's page list of the 11 devices was not extracted. **Unverified.** | **Similar** to S09 local Help and About. **Different** document. 1.75 Help art is a separate parity item. |
| H22. Preferences | `WB2AppController::OnPrefs` (`0x100037bf2`) returns immediately. `WB2Prefs::Load` (`0x1000064a2`) reads keys `DontAsk`, `AltTuning`, `WindowPos`, `MRU%ld`, and `LastDir`. | No Preferences title was recovered from the English menu nib. **Static** empty function and key strings. A hidden caller of `OnPrefs` would still do nothing. **Static** for that function. | **Different.** 1.75 has a preferences action in S09. HD's named function is empty. |
| H23. Device Info | `DeviceInfoDlg.xml`: Device, Version, Interface, Close, Rescan, device image id 52. `SetWidgets` (`0x10003b7ae`) prints the MIDI device name and, for `0x70005`, the model-byte suffix in the table above. `L6Version::GetVersion` fills the version widget. | Image 52 is the only kind-6 image in the 91-image bundle, 96 by 288. **Static.** What it depicts was not viewed. **Unverified.** | **Different.** 1.75 device identity is the 300/600 path, not this dialog. |
| H24. Invalid model and string-level errors | Event `0x0D` shows `EMDB` or `EMDP` (body versus pickup, selected by the event parameter). Event `0x0E` shows `ESLG` when the parameter is negative. | The producers were not opened. **Unverified** which edit raises them. | **Different** fourccs. 1.75 reports clip and DSP overload on other messages (V02). |
| H25. Extract all models | App command 3 calls `OnExtractAllModels`. | No matching title in the English nib strings that were recovered. **Unverified** as a shipped menu item. | **Different.** Not a 1.75 row. |
| H26. Startup files | `WB2App::InitInstance` (`0x10000372a`) references `FactoryPresets.bun`, `LastGuitarPresets.bun`, and `AltTunings.dat`. `ExitInstance` (`0x100004aaa`) references the last two. | Read versus write around each string was not opened. **Unverified** direction. Factory bundle structure is **static** in the cross-product evidence. | **Different** files from the 1.75 fixed bundle. |
| H27. Quick backup name | `BackupGuitarPresets` formats `"%s Backup %s-%02d-%d %d.%02d.%02d%s.bun"`. When its flag is set it labels the backup with the model name; otherwise the label is `User`. | This is a file name. **Static.** It does not by itself send SysEx. | **Different** from V07 Save Backup Bundle's `.vwb` container. **Similar** only as "write a dated library copy". |

`WB2Preset::ToSysEx` is 22 lines and was not expanded. The group generators
named under H07 exist as symbols. Their byte layouts are **unverified**.

## Files and built-in model data

File types, the factory bundle, the preset record, and the tuning record are
already measured in the cross-product evidence. This section records the
inventory facts and does not reopen those walks.

**Static**, from that document: `FactoryPresets.bun` is 74,492 bytes,
SHA-256 `aa39230491ceee7f49db8b1b7aca0d721ab6654d2b433b4e512b81d76fa48d1f`,
and both platforms match. Container `FORM/WB2B`, 12 `FORM/WB2K`, five
`FORM/WB2P` each, 60 presets. `PINF` is 12 bytes. The reader continues when
the first word is greater than 2. The writer emits version 3. The factory file's other two `PINF` words are `0x00070005` and
`0x0200006A`. The cross-product evidence leaves the meaning of the third
word opaque.
Groups and `PARM` counts: `PUP1` 5, `PUP2` 5, `PUP3` 5, `BODY` 11, `STRG` 6,
`ALTT` 7, `PIFX` 13, `SYST` 1. Each observed `PARM` payload is 12 bytes.
`LIST/META` holds `INAM`.

**Static**, same document: a tuning stream is `LIST/TUNE` with `THDR` and
six 8-byte `STRG` records (slot, pad, big-endian float). Slot `i` maps to
`ALTT` index `i + 1`, type 1. The Windows reader rejects an out-of-range
slot with `0x80000002`. The Mac reader skips it.

**Static**, `WB2Base.ast` both platforms, 12,800,737 bytes, SHA-256
`80286d1101f879affe3ebacc629d229e9690d9f0febd829778ca5a9baab9cfd3`,
`FORM/WB2A`. The loader evidence sampled 29 `MINF` names. A full walk of
`MINF` chunks in the Windows file found 58 chunks. The first printable
ASCII run in each chunk, in file order:

Bodies, inferred from the names and from the loader evidence's body
category (`id & 0xFF0000 == 0x100000`). The chunk's type field was not
parsed, so the body-versus-pickup cut is **inferred**:

1. Neutral Body
2. T-Model Custom
3. Spank
4. Lester Flametop
5. Special Bird
6. Special Special
7. R-Billy G-Brand
8. R-Billy Jetliner
9. Chime FullCircle
10. Chime FullCircle-12
11. Semi BluesKing
12. Semi Pokerface
13. Jazz Seventy Five
14. Jazz Super Four
15. Acoustic D
16. Acoustic D12
17. Acoustic 0
18. Acoustic G12
19. Acoustic J
20. Masonite Plank
21. Resonator Biscuit Bridge
22. Electric Sitar
23. Lester's Banjo
24. Tricone Resonator

Pickups, same inference, category `0x110000` in the loader evidence:

25. T-Model Neck
26. T-Model Bridge
27. Wide Range Humbucker Bridge
28. Wide Range Humbucker Neck
29. Spank Single Coil Neck
30. Spank Single Coil Middle
31. Spank Single Coil Bridge
32. Lester Neck
33. Lester Bridge
34. Special 90 Neck
35. Special 90 Bridge
36. Mini Humbucker Neck
37. Mini Humbucker Bridge
38. R-Billy Tron Neck
39. R-Billy Tron Bridge
40. R-Billy D'Almond Neck
41. R-Billy D'Almond Bridge
42. Toaster Neck
43. Toaster Bridge
44. Toaster Middle
45. Semi Humbucker Neck
46. Semi Humbucker Bridge
47. Dogear 90 Neck
48. Dogear 90 Bridge
49. Semi 90 Neck
50. Semi 90 Bridge
51. Jazz 90 Neck
52. Jazz 90 Bridge
53. 89 Neck
54. 89 Bridge
55. Lipgloss Neck
56. Lipgloss Bridge
57. Sitar Neck
58. Sitar Bridge

The catalog keys decoded model data by body word `0x42D` and by the first
pickup word, then stores asset ids. That map is **static** in the loader
evidence. It does not say which of these 58 names a given JTV, Standard, or
Shuriken model byte may use. **Unverified** per guitar.

`ALTT` is not a string in the AST. Parameter definitions come from
`AltTuningParamDefs`. **Static**, loader evidence. Seven entries. Numeric
domain and units remain unverified there.

`ShurikenBankNames` is referenced from `0x100023168`, `0x100022ef6`, and
`0x1000234c8`. The name strings were not decoded. **Unverified.**

`wb2.imb` is the image bundle. The cross-product evidence records the
Windows and Mac copies as a matching pair. **Static** by that citation.

## Artwork map

Searches covered local trees only. No network fetch and no device access.
Owner decision [#474](https://github.com/guirossibrum/VariaxWorkbench/issues/474)
names `assets/ui/workbench-hd/` as the place for Workbench HD device and
guitar art, using another local Line 6 app when Workbench HD has no image
of that device. This inventory does not copy those pictures. The map below
is the static filename and viewing record for that later copy.

Workbench HD pictures:

| Set | Count | What it is |
| --- | --- | --- |
| `Shared macOS and Windows/Artwork/wb2 (91559e6e133e)/` | 91 PNGs plus `manifest.json` | Ids 1 through 2002. Kinds: 36 of kind 1, 26 of kind 2, 17 of kind 4, 10 of kind 3, one kind 6, one kind 12. Image 1 is 780 by 80. Image 2002 is 80 by 58. **Static.** |
| Device Info image 52 | 1 | File `0051-00000034.png`, 96 by 288, kind 6, the only kind-6 image. `DeviceInfoDlg.xml` references image 52. **Static.** Subject **unverified**. |
| Images 14, 36, and 55 | 3 | `DeviceInfoDlg.xml` also references images 14, 36, and 55. Manifest: 14 is 50 by 100, kind 4; 36 is 500 by 3, kind 1; 55 is 48 by 576, kind 12. **Static.** |
| Browse `1 Full guitars` | 24 | `guitar-01.png` through `guitar-24.png`. **Static** names. Binding them in order to the 24 body names is **inferred** from the equal counts and is **unverified**. |
| Browse `2 Body close-ups` | 47 | `body-NN` frames, including 322 by 355 close-ups. **Static** count. |
| Browse `2a Bodies only` | 24 | **Static** count. |
| Browse `3 Pickups` | 52 | `pickup-01.png` through `pickup-52.png`. **Static.** The AST name list has 34 pickup-like names, so these sets are not one-to-one. **Static** counts. |
| Browse `4 Strings and strips` | 16 | **Static** count. |
| Browse `5 Interface artwork` | 91 | Same count as the manifest export. Byte identity of the two sets was not re-hashed. **Inferred** from the artwork README, which points at the 91-image export. |
| `WB2Base.ast` PNG export | 139 | **Static** count. Per-image model ids were not read. |
| Mac splash and icons | 6 | `WB2-Splash.png`, `MainApp.icns`, `Preset.icns`, `Bank.icns`, `Bundle.icns`, `Collection.icns`. **Static** filenames. |

Other local applications, searched for a filename that names one of the 11
products:

| Application | Images found for these products |
| --- | --- |
| POD HD500X Edit 2.27 | 303 numeric PNGs in one artwork export, with no product name in the filename. The app bundle also has `HD500X-splash.png` and `Icon_HD500_APP.icns`, `Icon_HD500_Bundle.icns`, `Icon_HD500_SET.icns`, `Icon_HD500_Tone.icns`. **Static** filenames. They were not opened, so a hardware faceplate is **unverified**. No filename names Helix, POD HD Pro, POD HD Pro X, POD HD500, JTV, Shuriken, or the USB interface. |
| Helix Stadium Native 1.4.1 | Numeric exports: cab/mic 35, an earlier main set 404, main 420. Named images are amp, cab, and I/O icons (`Model_Icon_Amp_Guitar_*`, `Block_IO_Guitar*`). **Static** filenames. None is `Helix`, `Helix LT`, `Helix Rack`, a POD HD host, or a Variax model. |
| Line 6 Central 1.06 | No artwork export. One filename matched a broad filter: `DeviceNotListedGrouper_c.png`. JSON step files name `Helix`, `Helix Rack`, `Helix LT`, `POD HD Pro`, `POD HD Pro SE`, and `POD HD500 SE`. **Static** JSON strings. Those files are not pictures. |
| Line 6 Updater 1.28 | The decompiled tree has audit exports and no image files. No extracted Updater package was present under `analysis/extracted/applications`. **Static** for this checkout. |
| Line 6 Monkey | 102 unique image filenames in the Mac app resources. Relevant names: `g11_1.png`, `g11_1std.png`, `g11_Shuriken.png`, `seamonkey.png`, `variax.png`. `monkey-1.78` repeats `g11_Shuriken.png`. No filename contains Helix, POD HD500, POD HD Pro, or POD HD500X. Older POD, PODxt, Vetta, and TonePort names are present and are outside this inventory. |

Pictures that were opened, with the product reading **inferred** from the
filename and the pixels:

| File | What the pixels show | Inventory use |
| --- | --- | --- |
| `g11_Shuriken.png` | One black double-cutaway guitar. | Shuriken. Does not split SR270 from SR250. |
| `g11_1std.png` | One black guitar with a white pickguard. | Variax Standard, from the filename. Model byte 5 is **inferred**. |
| `g11_1.png` | Three guitars side by side. | James Tyler family, from the `g11` prefix shared with the Shuriken file. Which body is JTV-59, 69, 89, or 89F is **unverified**. |
| `variax.png` | Two guitars, one red and one natural finish. | Generic Variax art. Not one of the 11 by itself. |
| `seamonkey.png` | A small grey interface box. | Variax USB Interface, **inferred** because MIDI id `0x700001` is named SeaMonkey. The PNG is not labeled with VID `0x0E41` or PID `0x534D`. |

### Devices with no product image

No image file in the searched applications is named for, or was shown to
depict, these products:

- Helix
- Helix LT
- Helix Rack
- POD HD500
- POD HD Pro
- POD HD Pro X

POD HD500X has editor splash art and icons only. A faceplate photo was not
found. James Tyler Variax has the three-guitar `g11_1.png` and the unlabeled
Workbench HD guitar renders. It does not have one verified image per
JTV-59, JTV-69, JTV-89, and JTV-89F. Shuriken has one Monkey image for both
SR270 and SR250. Variax Standard has `g11_1std.png` only under the filename
inference above. The Variax USB Interface has `seamonkey.png` under the
SeaMonkey name inference above.

## Comparison summary

**Inferred** against the Workbench 1.75 sequences in the parity history.

| Area | Verdict |
| --- | --- |
| Identity and version gate | **Different.** HD admits MIDI product `0x70005` with packed floors `0x01990070` and, on a `POD HD` port name, `0x0200006A`. |
| Direct versus hosted route | **Different.** USB Interface is one-shot SysEx and status `0xC0`. POD HD adds 512-byte slicing. Helix adds slicing plus status `0xCF` / `0xBF`. |
| Program change | **Similar** for status `0xC0` and a settle sleep. **Different** for Helix `0xCF` and for the 500 ms constant versus the 1.75 per-action waits. |
| Tone follow | **Similar** intent. **Different** controller (`0x4F` into `BODY` index 5, versus CC 79). |
| Body and pickup edits | **Similar** on-screen controls. **Different** or unverified on the wire. No `0x3B` path was found in the builders opened here. |
| Edit-buffer send | **Similar** in sending one `0x43`. Payload **unverified**. |
| Edit-buffer and stored read | **Different.** HD uses one `0x44` or chunked `0x21`. 1.75 uses two `0x3C` blocks. |
| Librarian | **Similar** 12 by 5 shape. **Different** commands (Upload and Download, not Sync, Write, and Read) and **different** lack of a bank-name `0x6C` / `0x6D` pair in the functions opened here. |
| Store step | **Similar** only because opcode `0x61` appears and `0x71` is a callback compare. **Different** procedure from `0x43`, 100 ms, `0x61`, wait `0x71`. |
| String levels | **Similar** opcode set `0x57`, `0x54`, `0x56`, including live updates and a cancel resend. Encoding **unverified**. |
| Alternate tuning and Pitch FX | **Different.** HD has `0x3D` / `0x1B` and a Pitch FX dialog. |
| Files | **Different** containers and group ids. |
| Undo | **Different.** HD has undo and redo commands. The parity history does not. |
| Bank names, DSP bypass, two-block metadata refresh | **Different.** Those 1.75 messages were not found in the HD builders opened here. |

Nothing in this table is **same** on the wire. Shared code is justified
later only where a #473 cross-check shows the same payload, and only for
that payload.

## Open questions for the Tyler 2.23 audit

These are the questions #473 can answer from the firmware image. They are
**unverified** here.

1. How is `L6Version` packed, and where do `0x01990070` and `0x0200006A`
   sit relative to a 2.23 image? The app treats the second constant as both
   the POD HD guitar floor and the switch from one `0x44` read to chunked
   `0x21` reads.
2. What does opcode `0x18` return for each model byte the app labels
   JTV-59, JTV-69, JTV-89, JTV-89F, Variax Standard, SR270, and SR250? The
   app's default arm labels unknown bytes, including 0 and 3, as JTV-59.
3. Is device id `0x05` what 2.23 expects on family `0x07`, and is program
   `0x7F` the current buffer for `0x44`?
4. Do the `0x43` and `0x44` payloads match Variax 3.10, or only the opcode
   numbers? HD's `SendPreset` nibbleizes a size divided by 6, calls
   `ToSysEx` at offset `0x0C`, and sizes the message as that SysEx length
   plus `0x14`. The reply path copies `0x1998` payload bytes from a
   `0x19A1`-byte `0x45` reply.
5. What is one `0x21` chunk? `RequestEditBuffer` queues 4 messages of 21
   bytes, with word window `0x111` and total `0x444`, into the same
   `0x1998` buffer. Does 2.23 implement that read, and what is a word?
6. String levels: six nibbleized words in a 44-byte `0x54`, an 8-byte
   `0x57` read, an 8-byte `0x56` store, and the zero-word sentinel
   `0F 0F 0F 0F 0F 07`. Does 2.23 use that encoding, and does it match
   3.10's `0x54` / `0x56` / `0x57`?
7. Alternate tuning: `0x3D` send allocated at `0x51` bytes, `0x1B` request,
   reply length `0x51` with `0x48` bytes kept from offset 8. What are the
   fields, and do Shuriken and JTV-89 use different tables inside 2.23?
8. What does the 9-byte `0x61` do, and is `0x71` its acknowledgement? The
   app sends `0x61` from transfer state 1 and then calls
   `GetPresetChecksum`, whose opcode was not opened. `0x66` is a separate
   callback compare and is unexplained.
9. Does 2.23 contain handlers for `0x3B`, `0x3C`, `0x4C`, `0x6C`, or `0x6D`
   even though the HD builders opened here do not send them?
10. Which of the 58 AST body and pickup names exist as model data in 2.23,
    and which names are legal for Standard and for each Shuriken? The app
    does not filter the asset cache by the connected model byte.
11. Bank names: `ShurikenBankNames` is a symbol in the app. Is a bank-name
    message present in 2.23, and is the 12 by 5 program numbering
    (`bank * 5 + slot`, programs 0 through 59) what the firmware stores?
12. Helix, Helix LT, and Helix Rack are not in this firmware image. The
    question for a later host pass, not for #473, is whether each model's
    MIDI port name contains `Helix` and whether any of them also contains
    `POD HD`.

## What this inventory does not claim

No device, USB, MIDI, or audio port was opened. No real `/proc` or `/sys`
path was read. Windows call chains were not re-derived. Encoded
`k…Enc` display strings were not decoded. The user-manual page list was
not extracted. `SendParam`'s per-control opcode, `SyncPresets`,
`GetPresetChecksum`, `SleepMode`, and the Pitch FX opcode bytes remain
unopened. A passing note in this file is not a hardware test and not
permission to send any of these messages.
