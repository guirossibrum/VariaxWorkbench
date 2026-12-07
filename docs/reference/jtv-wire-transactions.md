# Tyler Variax wire transactions

Layer 3 of [#503](https://github.com/guirossibrum/VariaxWorkbench/issues/503),
for [#505](https://github.com/guirossibrum/VariaxWorkbench/issues/505),
iteration 2. The macOS host is Workbench HD 2.15, Mach-O SHA-256
`531bbcf1a187afe4243c9e48af491acb64841f3986383bb099c69fd9a0be1fe8`,
image base `0x100000000`. The Windows host is the same product's
executable, SHA-256
`be268d1a7e22ce792e9055152a81bb013edd8047fb87c2236dd4bce057f8a3cd`,
2,801,152 bytes. Its decompile is stripped, so this page cites `FUN_`
addresses. Where a decompile dropped an argument, the claim cites the
PE bytes at the virtual address given. Device-side effects are cited
from [the Tyler 2.23 dispatch](../research/firmware-jtv-dispatch.md). This page is
the message order, the waits, and the framing on each route. It is not
a device capture.

Fixture transcripts are in [research/jtv-wire-usb-interface.json](../../research/jtv-wire-usb-interface.json),
[research/jtv-wire-identity.json](../../research/jtv-wire-identity.json),
[research/jtv-wire-transfers.json](../../research/jtv-wire-transfers.json),
[research/jtv-wire-live.json](../../research/jtv-wire-live.json) and
[research/jtv-wire-math.json](../../research/jtv-wire-math.json).
Short commands are complete hex. The 6,572-byte upload is one synthetic
all-zero program, not a factory preset.

## Labels

- **Static** means the bytes, counts or waits were read from the Mach-O,
  from the Windows PE, or from one of the four `L6SM` images named
  below. Ghidra pseudocode is not original source. A claim that says
  "PE" was checked in the executable bytes.
- **Emulated** means those bytes were executed offline in Unicorn, or
  the Windows bit operations were simulated in integer arithmetic. The
  nibble codec and `StringToVXWORDArray` ran in Unicorn. The `0x21`
  window packer was the integer simulation. None of those runs opened
  USB, MIDI or audio, and none called libm.
- **Linux libm, pending #504** means a C translation of the decompiled
  casts, linked with this machine's libm during iteration 1. Those
  numbers are listed so [#504](https://github.com/guirossibrum/VariaxWorkbench/issues/504)
  can compare them with Apple libSystem and the Windows CRT. Iteration
  2 did not recompute them. They are not Apple's math and not the
  Windows CRT.
- **Inferred** means the bytes follow from two static facts that have
  not been placed in one listing.
- **Unverified** means no listing or offline run settles it. Each such
  claim says what would settle it.

## Routes

`SetCurrentGuitar` (Mac `0x10001326c`, Windows `FUN_0040b240`) clears
both host flags, then searches the port-pair name. A case-sensitive
`Find` of `POD HD` sets the POD HD flag. A case-insensitive `FindNoCase`
of `Helix` sets the Helix flag. Both can be set. The direct Variax USB
Interface route is the case where neither substring is present. That
last sentence is inferred from the two tests; the function does not
compare the string `Variax USB Interface`.

The flag bytes sit at Mac `+0x60` and `+0x61`, and at Windows `+0x38`
and `+0x39`. That is object layout. The tests and the bytes they cause
match.

| Route | What the app changes | What it does not build |
| --- | --- | --- |
| Variax USB Interface, neither flag | One `SendSysexMessage` for every `SendMIDI` call. Program change status `C0`. Incoming status nibbles `B0` and `C0`, any channel. | No 512-byte slice and no VDI wrapper. |
| POD HD, POD HD flag | `SendMIDI` slices a message of at least 513 bytes into 512-byte pieces. Program change stays `C0`. On macOS, detection also requires guitar version `>= 0x0200006A` or it stores status 4. | The app does not build a VDI frame. The POD HD and Helix executables are not in this comparison. |
| Helix, Helix flag | Same 512-byte slice rule. Program change status `CF`. Incoming traffic must be exact `BF` or `CF`. If both flags are set, Helix wins the status choice because `ChangePreset` tests only the Helix flag. | Same absence of a VDI header. The Helix flag does not add the POD HD version floor. That floor's name test is only `POD HD`. |

## Windows host parity

Request bytes, slice boundaries, and the guitar-command state machine
match. The differences are the in-flight wait, two timeout-edge cases
in the busy-retry, object offsets, and the width of the stored checksum
word. There is no application retry of a guitar command on either host.

| Step | Windows | Request | Wait | Retry |
| --- | --- | --- | --- | --- |
| Select, already connected | `FUN_0040b240` inline, also `FUN_0040b0f0` | No guitar opcode. Sets abort flag `+0x120` (Mac `+0x1d8`), posts `0x3EA`, waits, clears the flag. | 10,000 ms | none |
| Identity `2A` | `FUN_0040b240` | `F0 00 01 0C 07 <id> 2A 01 F7` as `(buffer, 9, 500)`. Return ignored. | none | none |
| Identity `18` | same | `F0 00 01 0C 07 <id> 18 00 00 F7` as `(buffer, 10, 500)`. Wait only when that send is non-negative. | 5,000 ms. Timeout log `timedout waiting for guitar type response`. | none |
| Detect scan | `FUN_0040cdc0` | No guitar SysEx. Sleep 1,000, two scans at 500, sleep 500. Status 1..4 maps to `00000000`, `80009011`, `8000900D`, `80009012`; any other status is `80009001`. Then `SetCurrentGuitar` when the list changed and status is 1. | those four host waits | none |
| Program change | `FUN_0040b7a0` | Status `C0`, or `CF` when the Helix flag is set. Program `(bank * 5 + slot) & 0x7F`. Third struct byte 0. The 3-byte struct is what is passed to vtable `+0x44`. | `Sleep(500)` after a non-negative send | none |
| `SendMIDI` slice | `FUN_0040dfb0` | Both host flags clear, or length `<= 512`: one shot. Otherwise slices of 512 and a remainder. Length 512 is one shot; 513 starts a second piece. PE at `0x40dfca`: both flags zero, or `cmp ebx, 0x200; jbe`, takes the one-shot. Mac uses `< 0x201`. Same boundary. | One-shot and each slice pass timeout `0x7D0` (2,000 ms). PE at `0x40e05a` pushes `0x7D0`, the length, and the buffer. PE at `0x40e01a` does the same for a slice, then `FUN_0045caf0(5)` after every successful slice, including the last. | none of the guitar command |
| Port busy-retry | `FUN_00467ce0` | The inner send is unchanged. Return `0x9000` sleeps 10 ms and tries again until the caller timeout, then `0x8000900C`. Missing port returns `0x80009008`. Trace string `MIDIDevIO Syx Tx:`. Timeout argument is clamped to `0x7FFFFFFF`. | The 500 ms and 2,000 ms arguments bound this loop. They do not bound the in-flight completion wait. | the port send, while the return stays `0x9000` |
| In-flight completion | `FUN_0046b8f0` on Windows, `0x1000a975c` on macOS | The slice pointer and length, verbatim. No VDI header in either `SendMIDI`. | Mac: fixed 30,000 ms. Windows: `((length + 2) / 3) * 2` ms. | none past the busy-retry |
| Read `0x21` | `FUN_0040c1e0` | Four 21-byte windows. Integer simulation of the Windows nibble pack matches the Mac hex, including edit-buffer program `7F` and stored program `00`. | 5,000 ms each | none |
| Read below `0x0200006A` | same function | One 9-byte `44`. | 5,000 ms | none |
| Models read | `FUN_0040c4c0` | Always the 9-byte `44`, type 6. No version split. | 5,000 ms | none |
| Checksum at or above the floor | `FUN_0040cbe0` | `F0 00 01 0C 07 <id> 21 <program> 09 0C 0C 00 00 00 0B 0C 0C 00 00 00 F7`. PE: `cmpl $0x200006a, -0x40(%ebp); jb 0x40cd32`. | `SendMIDI`, then 5,000 ms | none |
| Checksum below the floor | `0x40cd32` | Sends nothing. PE: `mov $0x80000005, %ebx`, then that value in `eax`. | none | none |
| Edit-buffer `43` | `FUN_0040ba60` | 6,572 bytes. Count word `04 04 04 00 00 00`, six zero offset nibbles, 6,552 payload nibbles, `F7` at `+0x19AB`. Type 0, notify 1. | state machine, 5,000 ms | none |
| Store `43` then `61` | `FUN_0040bb80`, then `FUN_0040cec0` | Same 6,572-byte `43`, type 1. Log `WB2GuitarComm::SendPreset() msgSize %d` with `0x19AC`. Then 9-byte `61` only when the `43` status is still non-negative. | 5,000 ms, then 5,000 ms, then the checksum wait | none |
| `54` / `57` / `56` / `1B` / `3D` | `FUN_0040c800`, `FUN_0040ca50`, `FUN_0040cb60`, `FUN_0040c6c0`, `FUN_0040c5c0` | Same lengths and opcodes as the Mac builders. `57` and `56` are the 8-byte forms whose second opcode byte is `F7`. | `57` waits 5,000 ms. `56` and `54` do not. `1B` is type 4. `3D` is type 3. | none |
| `SendParam` | `FUN_0040b820` | BODY index 0 calls the edit-buffer upload. A positive PIFX index 0 builds a preload, sends it, sleeps 500 ms, then sends the generic parameter. Opcode `43` (`'C'`) queues type 5 with notify 1. Any other opcode is `SendMIDI` plus `Sleep(500)`. | as the Mac function | none |
| Transfer machine | `FUN_0040cec0` | Same type codes, same `71` / `66` decisions, same waiver, same abort drain. | 5,000 ms per queued message | none |
| Cancel | `FUN_0040cd80` | Message `0x3EA` calls `FUN_0045ca60`. Mac `0x100012e38` fires event `+0x1E0` on the same message. | the 10,000 ms wait above | none |

Recorded differences:

- In-flight wait. CoreMIDI waits a fixed 30,000 ms (`0x1000a975c`). WinMM waits `((length + 2) / 3) * 2` milliseconds (`FUN_0046b8f0`). A 9-byte identity message waits 6 ms, a 21-byte read waits 14 ms, a 512-byte slice waits 342 ms, and a 6,572-byte one-shot waits 4,382 ms. The caller timeout does not shorten the Mac 30,000 ms wait.
- Busy-retry edges. Windows decrements the remaining time only when the buffer pointer is non-null, so a null buffer that kept returning `0x9000` would not run down. Mac's loop condition treats an original timeout of 0 as "keep going". Real guitar sends pass a buffer and a positive timeout, so the 10 ms cadence matches on those calls.
- Checksum store. Windows copies a dword from `+0x164`. Mac stores a 24-bit little-endian word at `+0x248`. The request bytes match. The stored result's endianness was not compared as bytes.
- Object layout. Windows flags `+0x38` / `+0x39`, detect result `+0x140`, device-id byte `+0x3A`, abort flag `+0x120`. Mac flags `+0x60` / `+0x61`, detect result `+0x218`, device-id byte `+0x62`, abort flag `+0x1D8`. The transfer object is `0x4C` bytes on Windows and `0x70` bytes on macOS. These offsets are not wire differences.
- Detect registration. Windows `FUN_0040b240` derives `0x7007F` by ORing the matched product ID `0x70005` with `0x7F` for both detect and steady SysEx callbacks. Mac `SetCurrentGuitar` (`0x10001326c`) stores `0x7007F` directly for those registrations. Both use `0xFFFFFFFF` for any opcode. This is static host evidence.
- PIFX preload size. Windows `SendParam` calls `FUN_00418100` into a 516-byte local buffer. That function was not measured, so the Mac 78-word / 488-byte preload is not restated as a Windows byte count.
- Default preset name after a type 2 failure `-0x7FFFFFF7`. Mac names it `?` and loads `DAT_10014bfa8`. Windows calls `FUN_004176a0` and uses `DAT_004eee9c`. Those characters were not read.
- Incoming program change. The Windows machine applies byte `+0x168` after the queue as `bank = byte / 5`, `slot = byte % 5`, then clears it. The Mac rule that applies the byte immediately when no transfer is queued was not re-derived on Windows.
- Vtable slot numbers. The Mac parser calls slot `0xE0`. The Windows parser calls slot `0x6C`. The arguments match, as the detect section records. The slot numbers are not the same claim.

`OnProcessXfers` matches on the decisions that choose the next guitar byte. Timeout is `0x8000000A` (`-0x7FFFFFF6`). A type 0 timeout is waived when the deferred program byte is not `0xFF` (Windows `+0x168`, Mac `+0x24C`). The abort flag sets status `0x80000004` on later items and is cleared when the drain finishes. Type 2 with a nonzero checksum field reads the checksum first; a match sets progress to 100 and skips the download. The `0x43` wait's timeout test uses the `SendMIDI` return, so a `66` on the `43` skips the `61`. Type 1 then builds the 9-byte `61`. If that wait fires, the checksum runs even when status is already negative, and a negative checksum does not replace status. A non-negative checksum only stores the word. An old firmware that refuses the `0x21` can still finish a store whose `61` returned `71`. Type 2 failure loads a default and forces status 0. Types 0, 3 and 5 fall through. Type 4 calls `FUN_00405a20`. Type 6 calls `FUN_00404f90`. No application retry.

## Packetization

The 512-byte pieces are the bytes the app hands to CoreMIDI and to WinMM. Neither `SendMIDI` adds a VDI header, a USB-MIDI cable number, or a 4-byte class packet.

### CoreMIDI

`L6MIDIOutPortCoreMIDI::SendSysEx` (`0x1000a975c`) sends only when `bytesToSend` at `+0x28` is 0 and the complete byte at `+0x2C` is nonzero. Otherwise it returns `0x9000`, which is the value the busy-retry sleeps on. On a send it fills a 40-byte `MIDISysexSendRequest` at `this+0x18`: destination from `this+0x10`, the slice pointer, the slice length, complete cleared, completion `MIDIOutProc` (`0x1000a9b6c`), `refCon = this`. It calls `MIDISendSysex` (thunk `0x1000d1f3e`). The app does not build `MIDIPacket` lists.

Success waits 30,000 ms on `this+0x140`. `MIDISendSysex` failure returns `0x8000900B`. The wait timing out returns `0x8000900C`. `MIDIOutProc` returns without firing when request byte `+0x14` is 0. That byte is the request's complete flag. Otherwise it fires `refCon+0x140`.

Further splitting onto USB is CoreMIDI and the class driver. This binary does not name a USB packet size. A capture would.

### WinMM

`FUN_0046b8f0` returns `0x80009008` with no out handle, `0x80009006` for a null or zero length, and `0x9000` when `(in_ECX[0x20] & 6) != 0`. Otherwise it copies the slice verbatim into a `MIDIHDR` of `0x40` bytes, calls `midiOutPrepareHeader`, resets the event, calls `midiOutLongMsg`, and waits `((length + 2) / 3) * 2` ms. `midiOutOpen` is `FUN_0046bdf0`, callback `0x46BC40`, flag `0x30000`. Whatever WinMM does below `midiOutLongMsg` is outside this executable.

### Direct USB Interface port on macOS

`L6MIDIOutPortUSBDriver::SendSysEx` (`0x1000a9f46`) forwards the same slice pointer and length to the object at `this+0x10`, vtable `+0x30`. It adds no bytes. A missing object returns `0x8000900A`. The Windows driver section is where those bytes meet endpoints `0x01` and `0x82`, one layer below WinMM. Workbench HD does not call the driver IOCTLs itself.

### VDI hosts

POD HD and Helix change only the slice rule and the program-change status. The 512-byte slice, including a 428-byte remainder of the 6,572-byte upload, is the buffer passed to CoreMIDI or WinMM. No function in either executable builds a VDI frame around it. Framing inside the POD HD or Helix firmware is outside these two images.

### Incoming reassembly

`L6MIDIPacketizer::FeedSysExBytes` (`0x1000aa49a`) is a ring, not a USB framer. `F0` starts or restarts, following data bytes append while a start is open, `F7` closes and records a start index, and any other high byte cancels. `GetSysExPacket` (`0x1000aa418`) copies until `F7`. `ProcSysexMessage` (`0x1000a5a7c`) feeds the ring and calls vtable `+0xD8` once per start index. A feed failure resets the ring and returns `0x80009009`. This is neither the 512-byte slice nor a 4-byte USB-MIDI packet builder. The Windows `midiIn` path was not given this function-by-function read.

## Envelope and nibble codec

Every guitar SysEx built by these functions is
`F0 00 01 0C 07 <device-id> <opcode> … F7`. The builders store the first
four bytes as the little-endian constant `0x0C0100F0` on both hosts.
On the Mac success path the device id is `0x05`, written at
`GuitarComm+0x62` after MIDI product `0x70005`. Windows `FUN_0040b240`
stores the matched product's low seven bits at `+0x3A`, giving `0x05`.
Its PE instructions at `0x40b4e1`–`0x40b54b` also show `0x7F` on
failure and branch past the identity builders. The Mac failure path
does the same. Fixtures use `05`. These are static host findings.

`VXWORDToNibbleized` (`0x100030049`) writes six bytes, low nibble first:
`out[i] = word & 0xF; word >>= 4`. `NibbleizedToVXWORD` (`0x100030066`)
is the inverse. Unicorn executed both functions on 24 words, including
`0`, `0x444`, `0xCC9`, `0xCCB`, `0x7FFFFF` and `0xFFFFFF`. Each encoding
matched the formula and decoded back to the same 24 bits. That run is
emulated. The rows are in `research/jtv-wire-math.json`.

Examples, static once the codec is granted: `0x444` is
`04 04 04 00 00 00`, `0xCC9` is `09 0C 0C 00 00 00`, `0xCCB` is
`0B 0C 0C 00 00 00`, and `0x7FFFFF` is `0F 0F 0F 0F 0F 07`.

A full program is 1,092 words (`0x444`), 3,276 bytes, serialized as
6,552 nibbles (`0x1998`). `GetSysExSize` returns that 6,552.

The Windows `0x21` packer in `FUN_0040c1e0` uses the same shifts. Integer
simulation, with no libm, reproduced the four Mac edit-buffer windows
and the same windows with program byte `00`:

| Program | Chunk | Hex |
| --- | --- | --- |
| `7F` edit | 0 | `F0 00 01 0C 07 05 21 7F 00 00 00 00 00 00 02 03 03 00 00 00 F7` |
| `7F` | 1 | `F0 00 01 0C 07 05 21 7F 03 03 03 00 00 00 05 06 06 00 00 00 F7` |
| `7F` | 2 | `F0 00 01 0C 07 05 21 7F 06 06 06 00 00 00 08 09 09 00 00 00 F7` |
| `7F` | 3 | `F0 00 01 0C 07 05 21 7F 09 09 09 00 00 00 0B 0C 0C 00 00 00 F7` |
| `00` slot 0 | 0 | `F0 00 01 0C 07 05 21 00 00 00 00 00 00 00 02 03 03 00 00 00 F7` |
| `00` | 1 | `F0 00 01 0C 07 05 21 00 03 03 03 00 00 00 05 06 06 00 00 00 F7` |
| `00` | 2 | `F0 00 01 0C 07 05 21 00 06 06 06 00 00 00 08 09 09 00 00 00 F7` |
| `00` | 3 | `F0 00 01 0C 07 05 21 00 09 09 09 00 00 00 0B 0C 0C 00 00 00 F7` |

Chunk size is `0x111` words except the last remainder of `0x444`. The
end word is `start + count * 3 - 1`. The first window ends at `0x332`.

## Level and pitch math

Owned from here by [#504](https://github.com/guirossibrum/VariaxWorkbench/issues/504).
The formulas and the iteration-1 vectors are listed so that lane can
run them. The vectors are **Linux libm, pending #504**. Iteration 2
did not recompute them and did not call this machine's libm.

The bias doubles at Mac `0x1000e9e70`, `0x1000e9e80`, `0x1000e9e90`,
`0x1000e9ea0` and `0x1000e9eb0`, and the double eight bytes after each,
are `+0.5` and `-0.5`. That part is static from the Mach-O. Windows
`FUN_0040c800` uses the same clamp, bias and trunc steps and calls
`FUN_004ba790` for the power. That call was not executed.

`GlobalStringLevelToFractionalVXWORD` (Mac `0x10003046c`):

1. `power = pow(10, dB / 20)`.
2. Clamp that float to `[-1, 1]`.
3. Add `+0.5` when the clamped value is `>= 0`, and `-0.5` otherwise.
4. Truncate toward zero and keep 24 bits: `trunc(clamped * 8388607 + bias) & 0xFFFFFF`.

`pow` of a finite dB is non-negative, so the negative-bias branch did
not run for the samples below.

Inverse, Mac callback `0x100013676`: if bit 23 is set, sign-extend with
`| 0xFF000000` before the float conversion. Then
`dB = 20 * log10(float(value) / 8388607)`. The callback keeps the value
only inside `[-18, 0]`. Outside that interval the displayed value is 0.
Six zero nibbles skip `log10` and display 0.

Pickup gain multiplies the power by `0.0625` before the clamp. Preset
volume multiplies it by `0.5`. At 0 dB the iteration-1 words are
`080000` and `400000`.

`PitchToFractionalVXWORD`: `clamp(semitones / 12, -1, 1)`, then the
same trunc-and-bias step. No `pow`.

A computed word of zero is replaced, before a `0x54` send, by
`0F 0F 0F 0F 0F 07`. That substitution is static. Zero dB encodes as
`7FFFFF`, which is those same six nibbles, so a 0 dB send and a
substituted zero word are the same bytes on this libm.

| dB | Word | Inverse through the same libm | Display after the host clamp |
| ---: | --- | ---: | --- |
| 0 | `7FFFFF` | 0 | 0 |
| -1 | `721482` | -0.99999970 | about -1 |
| -6 | `4026E6` | -6.00000143 | about -6 |
| -12 | `2026F3` | -11.99999905 | about -12 |
| -18 | `101D3F` | -18 exactly on this libm | -18 |
| -24 | `081385` | about -24 | 0, because it is outside [-18, 0] |
| +1 | `7FFFFF` | 0 | 0, because the gain clamps at 1 before the word is built |

Pitch, same label: -12 semitones is `800001`, -1 is `F55555`, 0 is
`000000`, +1 is `0AAAAB`, and +12 and +24 are both `7FFFFF`.

What #504 owns is execution of the Apple libSystem `pow` and `log10`,
and of the Windows CRT, under emulation, then a byte comparison, and
one Rust result on all three operating systems. The rows above are the
test vectors.

## Byte and timing contract

Program number is `(bank * 5 + slot) & 0x7F`. Banks and slots are
zero-based. The 12 by 5 grid stays in 0..59. `0x7F` on a read is the
edit-buffer selector, not a store slot.

| Operation | Outbound bytes | Wait |
| --- | --- | --- |
| Detect | No guitar SysEx in the scan itself. `OnDetectGuitars` sleeps 1,000 ms, scans USB MIDI with a 500 ms budget, scans OS MIDI with a 500 ms budget, sleeps 500 ms, then `SetCurrentGuitar(0)` when the connection list changed and scan status is 1. The Windows function is `FUN_0040cdc0`. | Those four host waits. Static on both hosts. |
| Select guitar | `F0 00 01 0C 07 05 2A 01 F7`, then `F0 00 01 0C 07 05 18 00 00 F7`. Both use `SendSysexMessage` with timeout 500, not `SendMIDI`. The `2A` result is ignored. The `18` wait runs only when that send returns non-negative. | 5,000 ms on the detect event. No retry. |
| Program change | One MIDI struct, status `C0`, or `CF` when the Helix flag is set. Data byte is the program. A third byte is written 0. No SysEx. | `Sleep(500)` after a non-negative send. No reply wait. |
| Read edit buffer or a stored slot, version `>= 0x0200006A` | Four 21-byte `21` messages. Edit buffer uses program `7F`. Slot uses the program number. Windows are bytes `000–332`, `333–665`, `666–998`, `999–CCB`. The Windows packer matches these bytes. | Each message is one shot. The transfer waits 5,000 ms per message. No retry. |
| Read below that floor | One 9-byte `44`, program byte `7F` for the edit buffer or the program number for a slot. `RequestPresetForModels` always sends this `44` and has no version split. | Same 5,000 ms transfer wait. Firmware 2.23 has no `44` handler. |
| Checksum | `F0 00 01 0C 07 05 21 <program> 09 0C 0C 00 00 00 0B 0C 0C 00 00 00 F7`. Range `CC9–CCB`. Below the floor both hosts send nothing and return `0x80000005`. | The 2,000 ms argument is the busy-retry budget. In-flight completion is 30,000 ms on CoreMIDI and `((length + 2) / 3) * 2` ms on WinMM. Then 5,000 ms on the guitar event. |
| Edit buffer upload | One `43`: count `04 04 04 00 00 00`, offset six zeros, 6,552 nibbles, `F7`. Total 6,572. Transfer type 0. | 5,000 ms for an 8-byte `71` or `66`. No `61`, no checksum, no 100 ms gap. |
| Store | The same `43` as transfer type 1. After a non-negative send and a wait that is not the timeout path, one 9-byte `61` and the program byte. Then the checksum read when the `61` event fires. | 5,000 ms after `43`, 5,000 ms after `61`, 5,000 ms for the checksum. One attempt each. |
| Global string set `54` | 44 bytes: opcode `54` and six words. | `SendMIDI` only. No reply wait. |
| Global string get `57` | `F0 00 01 0C 07 05 57 F7`. | 5,000 ms. The callback requires length `0x2C`. |
| Global string save `56` | `F0 00 01 0C 07 05 56 F7`. | No reply wait. Firmware 2.23 still sends `71`. |
| Knob tuning read `1B` | 9 bytes, selector `(index + 1) & 0x7F`. Transfer type 4. | 5,000 ms. Callback requires length `0x51` and copies `0x48` bytes from offset 8. |
| Knob tuning write `3D` | 81 bytes: opcode `3D`, selector, 72 bytes from `WB2AltTuning::ToSysEx`. Transfer type 3. | 5,000 ms for an 8-byte `3D`. An 8-byte `71` does not satisfy this type. |
| Live parameter, opcode other than `43` | `SendParam` builds one SysEx and calls `SendMIDI`. | `Sleep(500)`. No ACK wait. |
| Live parameter, opcode `43` | Queued as transfer type 5. | 5,000 ms for `71` or `66`. No extra 500 ms sleep. |
| Cancel | `AbortTransfers` sets the abort flag, posts message `0x3EA`, and waits. Both message maps fire the wait's event on `0x3EA`. | Up to 10,000 ms. No cancel opcode. |

There is no second send after a timeout or a `66`. Workbench 1.75's 100 ms
gap before `61` is not in this state machine. The only resend is the
`0x9000` port busy-retry inside `SendSysexMessage`.

### Identity and detection

The Mac scan callback (`0x100015f94`) accepts a device only when
`(id & 0x7F0000) == 0x70000` and `id == 0x70005`. Otherwise it stores
status 3. A version below `0x01990070` stores status 2. A port name that
contains `POD HD` and a version below `0x0200006A` stores status 4.
`OnDetectGuitars` (Mac `0x1000159fa`, Windows `FUN_0040cdc0`) turns
status 1..4 into `00000000`, `80009011`, `8000900D`, `80009012`. Any
other status becomes `80009001`. The inventory maps `8000900D` to
`EICG`, `80009011` to `EICV` and `80009012` to `EHDU`. Version packing
is the formula in the dispatch page: 2.23 with no build is
`0x02230000`, above both floors, so the audited firmware takes the
`21` read path. The `44` request remains host-static for older
firmware. Windows `FUN_0040d4a0` checks the same family and exact ID,
minimum version and POD HD floor, recording statuses 3, 2 and 4 on
the corresponding failures. These are static scan predicates, not
physical model verification.

`JTVDetectCallback` stores one byte and fires the detect event. Mac
`0x100013d92` stores `(char)param_4` at `+0x218` and fires `+0x210`.
Windows `FUN_0040df70` logs `Got JTV branding prodid 0x%x, opcode %d`
with `param_3` and `param_4`, stores `(char)param_4` at
`param_2+0x140`, fires through `FUN_0045ca60`, and returns 1. The
offsets differ. The byte is the same SysEx index.

That index is 6, the first byte after `F0 00 01 0C 07 <id>`.

Mac `L6MIDIDeviceIO::CheckNextSysexPacket` (`0x1000a5476`) copies the
first `0x14` bytes. Bytes 1..3 must be `00 01 0C`. When byte 4 is
neither 1 nor 3, it calls vtable `+0xE0` with
`(byte4 << 16) | byte5`, byte 6, the packet index, and the length.
`HandleSysexPacket` (`0x1000a5022`) is the 4-uint filter that accepts
an exact id or a low-15-bits `0x7F` match with equal family bits, then
calls the user callback as `(this, user, param_1, param_2, param_3,
param_4)`. So `param_3` is `(byte4 << 16) | byte5` and `param_4` is
SysEx index 6. Static Mach-O verification closes the slot: the
`L6MIDIDeviceIO` constructor (`0x1000a5b90`) installs vtable address
`0x1001444d0`, and its `+0xE0` entry at `0x1001445b0` points to
`HandleSysexPacket` at `0x1000a5022`.

Windows `FUN_00469460` copies `0x14` bytes the same way and calls
vtable `+0x6C` with the same four values. `FUN_00469990` is the filter.
PE at `0x469A15`–`0x469A2E`, after a match, pushes six cdecl arguments
and calls the callback. The push that becomes `param_4` is the opcode
the filter compared with the record, which is parser argument 2, which
is SysEx byte 6.

Both host filters accept the registered ID `0x7007F` for any device ID
with matching family bits and the registered opcode `0xFFFFFFFF` for any
opcode. They also support exact ID and opcode matches and a fully
wildcarded ID. The registration boundary applies to both the detect and
steady callbacks. This matching behavior is static; it does not prove
that a physical device produced a matching response.

The 2.23 listing says selector 0 of opcode `18` returns the `Y:0757`
configuration as that first payload byte, with no echoed `18`. Device
Info's model names for values 1, 2, 4, 5, 6 and 7 are in the dispatch
page. The static host admission path is shared by JTV and Variax
Standard; physical model coverage is unverified. On success Windows
copies `+0x140` into `connection+0x18` and
logs `guitar type %d`, then registers `FUN_0040d7b0` and
`FUN_0040dd40` in place of the detect callback.

### Reads

Edit-buffer chunk 0, device `05`, is
`F0 00 01 0C 07 05 21 7F 00 00 00 00 00 00 02 03 03 00 00 00 F7`.
The other three starts and ends are `333/665`, `666/998` and `999/CCB`.
Each window is `0x111` words because 1,092 divides by 273. The callback
reads a start word at offset 8 and an end word at offset 14, then unpacks
MIDI bytes at offset 26. It does not read an extent word. The 2.23
listing echoes the program, the endpoints and extent 3,276 before the
data, and packs seven low seven-bit bytes plus a high-bit byte. 819 data
bytes are 117 exact groups, 936 packed bytes. A frame of 26 bytes, 936
packed bytes and `F7` is 963 bytes. The dispatch page's "27 framing
bytes" counts that terminator. The alignment of the extent word with
offsets 20..25 is inferred from those two layouts. A capture would settle
it.

For a three-byte unpacked range the Mac callback stores the bytes
little-endian at `+0x248`: low 16 bits from the first two bytes, third
byte at `+0x24A`. Windows copies a dword from `+0x164`. That width
difference is static. Whether the on-wire bytes are the numeric 24-bit
checksum or a reversed word is unverified against a program image.

A type 2 transfer with a nonzero expected checksum reads `CC9–CCB` first.
An equal word sets progress to 100 and skips the four downloads. A
timeout, or the version-floor refusal, leaves progress alone and the
download runs. `SyncPresets` can pass a `SYST` word into that field.
`DoReceivePresets(false, true)` is the detect path that asks for it.

The host expands each unpacked byte into a low nibble and a high nibble
in the `0x1998` buffer. That matches the six-nibble word layout. It is a
different packing from the 8-to-7 MIDI layer: the MIDI layer restores
bit 7, then this step splits nibbles.

### Upload and store

`SendEditBuffer` (Mac `0x100014138`, Windows `FUN_0040ba60`) and
`SendPreset` (Mac `0x1000143e6`, Windows `FUN_0040bb80`) both emit the
6,572-byte `43`. The edit-buffer transfer type is 0. The store transfer
type is 1. Mac `CommitPresets` (`0x10000d038`) calls `SendPreset` once
per array element, with the notify flag set only on the last call. On a
non-negative result it posts app event `0x1B`. The event's integer is
the raw difference of the array end and begin pointers. The function
adds no SysEx of its own.

The synthetic all-zero body is SHA-256
`059fcf144e7b4b697696ce8d12634babe43847039a6ce8746a94088d2b07a16d`
and its header is `F0 00 01 0C 07 05 43 04 04 04 00 00 00 00 00 00 00 00`.
On a direct route that is one send. On POD HD or Helix it is 13 sends:
12 of 512 and a remainder of 428, with 5 ms after each, including after
the remainder. `6,144 + 428 = 6,572`. Both hosts share that cut.

`OnProcessXfers` (Mac `0x100015adc`, Windows `FUN_0040cec0`) then does
the following for type 1. The `43` wait is 5,000 ms. A timeout sets
status `0x8000000A` and does not send `61`. A `66` sets status
`0x80007104` while the wait is still satisfied, the status is negative,
and `61` is not sent. A `71` leaves status 0. Only then does the machine
send `F0 00 01 0C 07 <id> 61 <program> F7` and wait 5,000 ms. A timeout
there sets `0x8000000A` and skips the checksum. If the event fires, it
calls `GetPresetChecksum` even when that event was a `66`. A checksum
failure does not replace a status that is already 0, so an old firmware
that refuses the `21` read can still finish a store whose `61` returned
`71`. The 2.23 `61` handler replies `71` even when the slot or the
trailer keeps it from programming flash. An ACK is not proof the slot
changed.

After any error the abort flag stops later transfers with status
`0x80000004`, and the flag is cleared when that drain finishes.
`AbortTransfers` sets the same flag, posts `0x3EA`, and waits up to 10
seconds. Mac message map `0x100012e38` handles 1000 as
`OnDetectGuitars`, `0x3E9` as `OnProcessXfers`, and `0x3EA` as
`Fire(this+0x1E0)`, and each branch returns. Windows `FUN_0040cd80`
handles the same three messages: 1000 calls `FUN_0040cdc0`, `0x3E9`
calls `FUN_0040cec0`, and `0x3EA` calls `FUN_0045ca60`. The Windows
decompile shows no explicit event argument on that call; the thiscall
receiver may have been dropped. The message that ends the cancel wait
is `0x3EA` on both hosts.

Type 0 ignores a timeout only when a deferred program byte is present.
Otherwise a timeout is `0x8000000A`. Types 0, 1 and 5 accept an 8-byte
`71` as success and an 8-byte `66` as `0x80007104`. The accepted frames
are `F0 00 01 0C 07 <id> 71 F7` and the same with `66`. The 2.23 reply
helper emits a six-byte header, which matches that length. It is still
not a capture.

Type 2 completion calls `FromSysEx` on the 6,552 nibbles unless progress
is already 100. Failure `-0x7FFFFFF7` loads the default image named in
the parity section, clears the modified flag and forces status 0. That
image was not decoded.

### Live edits and dialogs

`SendParam` (Mac `0x100013e2a`, Windows `FUN_0040b820`) sends the full
edit buffer for BODY index 0. For a positive PIFX index 0 the Mac
function first sends `LoadPitchFXModelSysEx`, which is opcode `43`,
count `0x4E` (78 words) at offset `0x2AE`, then sleeps 500 ms, then
sends the generic parameter message. The 78 words are preset data and
are not invented in the fixture. The header plus those words is 488
bytes, under the 513-byte slice threshold, so it is one shot on every
route. Windows reaches a preload through `FUN_00418100`; that size was
not re-measured.

Other opcode `43` builders queue type 5: pitch FX pitch is count 6 at
offset `0x2A8`; preset alt tuning is count 6 at offset `0x41C`; pitch FX
mix is count 12 at offset `0x2F0`. The fixture bodies use zero words,
which is the pitch formula at +0 semitones for the pitch builders and a
zero scalar for the mix. `SendStringLevels` sends opcode `7F`, subtype
`05`, and six scalar words, 45 bytes, and neither that function nor its
preset setter sleeps. `SendAltTunings` and the pitch FX senders queue
type 5 when the opcode is `43`, which those builders set.

`37` carries one word. The saved-tone builder uses
`round(position * 255 + 0.5)` only when the save flag is set. Disabling
the save sends `0x1FF`. The fixture's `0x80` word is synthetic, not that
rounding. `14` is two complementary scalar words. Preset volume is `7F`
subtype `08` and one word. The opcode table in the dispatch page matches
these builders.

Global `54` is 44 bytes and does not wait. Global `57` waits 5,000 ms
for 44 bytes: six words at offsets 7, 13, 19, 25, 31 and 37. Global `56`
does not wait. Knob `1B` for UI index 0 is
`F0 00 01 0C 07 05 1B 01 F7`. The 81-byte `3D` write copies 72 bytes
from `ToSysEx`: six pitch words, then six name words. The host accepts
only an 8-byte `3D` for type 3. The 2.23 listing says the reply is that
8-byte `3D`.

For type 4, the 2.15 MIDI callback checks opcode `1B`, length 81 and the
active transfer type, then copies 72 bytes from offset 8; it does not compare
the selector. `NibbleizedToVXWORD` masks each input to its low nibble.
`WB2AltTuning::FromSysEx` converts six pitch words and six name words. This
is static host evidence, not a physical capture ([#534](https://github.com/guirossibrum/VariaxWorkbench/issues/534)).

`PingGuitar` redetects with a 250 ms budget and sends no SysEx. If that
fails and the caller asked, it clears connections. `SleepMode` closes
or opens the host MIDI ports and sends no SysEx.

Incoming CC `4F` is ignored when `ignoreToneKnobFlag` is set; otherwise
the host applies `value / 127` to BODY index 5 and then clears the flag.
A program change while a transfer is queued is stored and applied after
the queue as `bank = byte / 5`, `slot = byte % 5`. On macOS, with no
transfer, it is applied immediately and the flag is set so the next tone
CC is ignored once.

### Name words

`StringToVXWORDArray` packs 18 bytes as six 24-bit words. The first
character of each trio is the high byte:
`word = (c0 << 16) | (c1 << 8) | c2`, then the next trio, through
characters 15, 16 and 17. Windows `FUN_00404e90`, called from alt-tuning
`ToSysEx` (`FUN_00405820`), is that formula read from the listing:
`strncpy` of `0x12` bytes, then from index `0x11` downward each `0x00`
becomes `0x20` until a nonzero byte or index 0. An empty name is
eighteen spaces, and the six words are `0x202020`.

Mac `0x10003055c` was executed in Unicorn. `strncpy` was stubbed at the
call site. No libm. The executed words match the Windows formula on
every sample. The Mac instructions (`shll $0x18`, `sarl $8`, mask
`0xFFFFFF00`, OR the next byte) are the same high-byte-first packing.
Label: emulated on macOS, static on Windows.

| Bytes | Six words |
| --- | --- |
| empty | `202020 202020 202020 202020 202020 202020` |
| `A` | `412020 202020 202020 202020 202020 202020` |
| `Ab` | `416220 202020 202020 202020 202020 202020` |
| `ABC` | `414243 202020 202020 202020 202020 202020` |
| `DROP D` | `44524F 502044 202020 202020 202020 202020` |
| `123456789012345678` (extra ignored) | `313233 343536 373839 303132 333435 363738` |

## Variax USB Interface below MIDI

Vendor control on endpoint 0 is IOCTL `0x222010` and `0x22200C`. Bulk
or interrupt data uses endpoint address `0x01` and endpoint address
`0x82`. The vendor IOCTLs do not submit those pipes. Workbench HD does
not call any of these IOCTLs. They sit under WinMM.

Four images were compared. Hashes differ, so the files are not
byte-identical. Within one bitness, the decompiled bodies of the
constructor, the IOCTL dispatch, the 32-byte slicer, and the read start
are text-identical. That is a pseudocode compare of those functions,
not a claim that every instruction in the file matches.

| Image | SHA-256 | Bytes |
| --- | --- | --- |
| Workbench HD 2.15 and Variax Workbench 1.75 bundled x86 `L6SM.sys` | `a6bc1c679e2cc5f551b6f4d6a2eff0c2f96aafc4cb0bf9832cf4265a26919dc7` | 39,296 |
| Standalone Variax USB 1.0.7.2 x86 `L6SM.sys` | `b109c86093a54a33b8eff7f677053f3ca1960c3c304a137ed6ea776f4f17c5d7` | 39,296 |
| Both products' bundled x64 `L6SM64.sys` | `46fa39b889ed159aa47a346c76b01e712537feeb0c796de831e5683821b7dc8a` | 66,176 |
| Standalone 1.0.7.2 x64 `L6SM64.sys` | `9310af69e22afd33a3e044bafcdd0a0fd142b1631f7dc679d234deeca2a0c774` | 66,176 |

x86 functions compared: constructor `0x11B24`, IOCTL `0x11C78`, slicer
`0x120CE`, read start `0x1263A`. x64 functions compared: constructor
`0x12530`, IOCTL `0x12810`, URB builder `0x17F50`, read `0x13720`.
Image base of the x86 standalone decompile is `0x10000`. The standalone
x86 PDB is `l6sm.pdb` GUID `1c3189c1-f5b2-4ee5-8dd6-5158ebb7d808` age 1,
and the names are absent. The standalone x64 PDB GUID is
`d2c38a0f-974d-4ed7-b192-aba7cb3600cd` age 1. Both x86 constructors
register `0x01` and `0x82` through `FUN_0001688d` with size argument
`0x20`, plus a 512-byte pool tagged `0x206D6457` (`Wdm `). Both x64
constructors register the same two addresses through `FUN_0001a1d0`
with the same `0x20`. Do not copy PODxt Live endpoints `03/84` or
`05/86` onto PID `0x534D`. The match is VID `0x0E41`, PID `0x534D`.

### Endpoint 0x01, IOCTL 0x222008

x86: `0x222008` calls `FUN_00010cfc`, which calls `FUN_000120ce`. The
slicer walks the caller `SystemBuffer` (`IRP+0x0C`; input length at
stack location `+8`) in chunks of `0x20`, and a final chunk of the
remainder. Each submit goes through `FUN_00011d42` on the pipe object
registered as address `0x01`, and the length of one submit is below
`0x21`.

URB builder `FUN_000157f4` writes length `0x48`, function 9
(`URB_FUNCTION_BULK_OR_INTERRUPT_TRANSFER`), `TransferBuffer` equal to
the caller pointer, and `TransferBufferLength` equal to the caller
length. It adds no SysEx header and no USB-MIDI header. Transfer flags
are bit 0 when the last character argument is nonzero
(`USBD_TRANSFER_DIRECTION_IN`) and bit 1 when the short-transfer
character is nonzero (`USBD_SHORT_TRANSFER_OK`). The `0x11D42` call
passes both characters as 1, so the flags are 3.

Endpoint address `0x01` has direction bit 7 clear, which is the usual
OUT encoding, while the flag word says IN. Both numbers are static.
This page does not rename the pipe. The timeout is 5,000 ms. URB status
`0x102` becomes `0xC0000001`. Cancel byte `this+0x8E` returns
`-0x3FFFFD4A`. `FUN_00011eca` resubmits with the same two flag
characters. Who turns a SysEx slice into the IOCTL buffer is above this
driver and was not found in Workbench HD.

x64: `FUN_00012810` has the same IOCTL codes `0x222000` through
`0x222020`. `0x222008` calls `FUN_00010b20`, which calls `FUN_00012cd0`.
That slicer uses the same `0x20` rule: remaining below `0x21` is one
submit, otherwise `0x20` and advance. Cancel byte `+0xDA` returns
`-0x3FFFFD4A`. URB builder `FUN_00017f50` writes function 9 and a length
field of `0x80`. That `0x80` is the 64-bit URB size; the x86 field is
`0x48`. The payload length is still the caller's chunk. Flag bits follow
the same two characters. `FUN_00012ac0` calls the builder with length
`0x20` and a last character of 1. The per-chunk submit `FUN_000129c0`
was not disassembled, so its flag characters are inferred from that
`FUN_00012ac0` call.

### Endpoint 0x82, IOCTL 0x222004

x86 `FUN_0001263a` starts a read of `0x20` bytes from the buffer at
`reader+0x2C`, completion `FUN_000125e4`. The decompile of `FUN_00012a7a`
is not usable. The PE bytes call `FUN_000157f4` with `ecx` equal to the
pipe at `reader+8`, which the constructor registered as `0x82`,
direction-in 1, short-ok 1, flags therefore 3, and the caller buffer
and length. On URB status 0, the completion calls `FUN_00012336` with
the transferred length at URB `+0x18`. That function copies those bytes
into the queue and then asks `FUN_00011eca` for another `0x20`.

IOCTL `0x222004` calls `FUN_00010d4e`, which calls `FUN_00012398`. That
copies queued bytes into the caller `SystemBuffer` and writes the count
to `IRP.IoStatus` at `+0x1C`. The copy adds no header. x64 `FUN_00013720`
submits a `0x20` read through `FUN_00013d50`. The x64 completion copy
was not read line by line; the submit length and URB function match.

The 32-byte payloads are the driver's own buffer, transferred with URB
function 9 and copied as-is. These functions do not wrap them in SysEx.
Whether the 32 bytes are USB-MIDI class packets is not decided here.

### Vendor control, endpoint 0

Both IOCTLs build an URB whose function code is `0x17` and whose length
is `0x50`. `0x17` is the public constant
`URB_FUNCTION_VENDOR_DEVICE`. The direction field is 0 when setup bit 7
is clear, and 3 when it is set, because the caller also passes the
short-transfer flag. The numeric field is static. The WDK names are the
constants for those numbers. These URBs do not use pipes `0x01` or
`0x82`.

IOCTL `0x222010` is host-to-device. The caller buffer is at least 16
bytes, the count at offset 2 is below 9, and the uint16 at offset 0 is
`wIndex`. Setup is `bmRequestType 0x40`, `bRequest 0x67`,
`wValue 0x0022`, `wLength = count`, data at buffer offset 3. A relative
timer of `-10,000,000` in 100 ns units is one second. The driver polls
until the status byte is not `0xFF`. Status `0xAA` becomes
`0xC0000001`.

IOCTL `0x22200C` first sends a zero-length host-to-device setup:
`0x40`, request `0x67`, `wValue 0x0021` with the count in the high byte,
`wIndex` the same uint16. After the same one-second poll it sends
device-to-host `0xC0`, request `0x67`, `wValue 0x0013`, `wIndex 0`,
`wLength = count`. A count of 0 is rewritten to 1 and the following
compare then skips that read.

The macOS app never calls these IOCTLs. It calls `SendSysexMessage`.
The macOS `Line6VariaxUSB.kext` plist is an AppleUSBMergeNub match for
VID `0x0E41` PID `0x534D` and has no endpoint table.

## Failure boundaries

- No guitar returns `0x80007000` from the send builders and from the
  Windows checksum (`mov eax, 0x80007000`). The string-level getter
  returns `-0x7FFF9000`, the same 32-bit pattern.
- Missing product `0x70005` during select returns `0x80000008` and
  sends no `2A` or `18`.
- A transfer timeout is `0x8000000A`. The machine does not resend the
  guitar command and does not continue to `61` after a `43` timeout.
  The `0x9000` loop is the port busy-retry only.
- `66` on the `43` stops the store before `61`. `66` on the `61` still
  attempts the checksum read, and the transfer stays failed.
- A short `1B` copy sets `-0x7FFFFFFF`. A short `45` copy sets
  `0x80000001`. Those are the same bits. A `21` whose copy length
  differs from the reported length is dropped with no event.
- Version below `0x0200006A` skips the checksum send and returns
  `0x80000005`. The store can still succeed on `71`.
- After `61` has been sent, a timeout leaves the slot unknown. Firmware
  can ACK without programming. Read-back of `CC9–CCB` is the host's
  check, and it is one word, not the 1,092-word image.
- Cancel has no guitar opcode. Message `0x3EA` fires the wait. Later
  queued work gets `0x80000004`.
- `PingGuitar` and `SleepMode` move no guitar bytes. Closing the ports
  does not send `2A 00`.
- CoreMIDI completion timing out returns `0x8000900C`. `MIDISendSysex`
  failing returns `0x8000900B`. A missing USB Interface port object
  returns `0x8000900A`. WinMM reports a missing handle as `0x80009008`
  and a null or empty buffer as `0x80009006`.

## Offline reproduction

The nibble rows were produced by mapping the Mach-O `__TEXT` into
Unicorn and calling `0x100030049` and `0x100030066`. The name-word rows
were produced by mapping `__TEXT`, `__DATA` and `__LINKEDIT` (not
`__PAGEZERO`) and calling `0x10003055c`, with `strncpy` stubbed and the
stack-cookie slot pointed at a dummy cookie. The `0x21` windows were
produced by integer simulation of the Windows shifts. No USB, MIDI,
audio, `/proc` or `/sys` access was used.

The level and pitch rows were produced in iteration 1 by compiling the
decompiled casts with `gcc -O0 -lm` on this machine. Iteration 2 did
not run that program again. Those rows are Linux libm, pending #504.
The original libSystem `pow` and `log10`, and the Windows CRT, were not
called. A factory preset was not copied into the fixtures. The private
run log is `analysis/reports/505-jtv-wire-emulation.txt` in the main
checkout, outside this worktree.

## What remains unverified

| Gap | What would settle it |
| --- | --- |
| USB packet size under CoreMIDI, and under WinMM below `midiOutLongMsg` | A capture, or those drivers. The 512-byte app slice still stands. |
| VDI frames inside POD HD and Helix | Those device images. Neither Workbench HD executable builds one. |
| Whether the 32-byte `0x01` / `0x82` payloads are USB-MIDI class packets, and who fills the `0x222008` buffer | The class layout in a capture, and the driver above `L6SM` that builds the IOCTL. The URB function, flags and copy are already static. |
| Direction flag 3 on endpoint address `0x01` | A descriptor, or a capture. The address byte and the flag are both recorded. |
| x64 `FUN_000129c0` flag characters | Disassemble that submit. The slicer and `FUN_00017f50` are already read. |
| On-wire `21` reply, and checksum endianness (`+0x164` dword versus Mac 24-bit) | One captured 963-byte chunk, or a firmware trace of `P:0x39E8` compared with a known word |
| `44` / `45` on firmware 2.23 | Already absent in the dispatch. A capture can only confirm silence. |
| Apple libSystem and Windows CRT float bits | #504, using the formulas and vectors in the math section |
| Windows PIFX preload length and `DAT_004eee9c` | Read `FUN_00418100` and that string |
| `FromSysEx` default image bytes | Decode `DAT_10014bfa8` / `FUN_004176a0` |
| Windows `midiIn` reassembly, and immediate program-change apply | The Windows counterparts of `FeedSysExBytes` and of the Mac no-queue branch |
| Rig timing, flash completion, and whether a `71` means the slot changed | An owner-run capture. This page does not authorize one. |
