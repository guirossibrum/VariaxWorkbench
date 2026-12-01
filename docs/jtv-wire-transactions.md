# Tyler Variax wire transactions

Layer 3 of [#503](https://github.com/guirossibrum/VariaxWorkbench/issues/503),
for [#505](https://github.com/guirossibrum/VariaxWorkbench/issues/505).
The host is Workbench HD 2.15, macOS Mach-O SHA-256
`531bbcf1a187afe4243c9e48af491acb64841f3986383bb099c69fd9a0be1fe8`.
Addresses below are that image. The Windows executable is stripped and was
not compared instruction by instruction, so Windows host parity is
unverified. Device-side effects are cited from
[the Tyler 2.23 dispatch](firmware-jtv-dispatch.md). This page is the
message order, the waits, and the framing on each route. It is not a
device capture.

Fixture transcripts are in [research/jtv-wire-usb-interface.json](../research/jtv-wire-usb-interface.json),
[research/jtv-wire-identity.json](../research/jtv-wire-identity.json),
[research/jtv-wire-transfers.json](../research/jtv-wire-transfers.json),
[research/jtv-wire-live.json](../research/jtv-wire-live.json) and
[research/jtv-wire-math.json](../research/jtv-wire-math.json).
Short commands are complete hex. The 6,572-byte upload is one synthetic
all-zero program, not a factory preset.

## Labels

- **Static** means the bytes, counts or waits are in the Mach-O or in the
  standalone Windows x86 driver image named below, as read from Ghidra
  pseudocode or from the file's data. Pseudocode is not original source.
- **Emulated** means those bytes were executed offline. The nibble codec
  ran in Unicorn private memory. The level formulas ran as a C translation
  of the decompiled casts, linked with this machine's libm. Neither run
  opened USB, MIDI or audio, and neither called Apple's libSystem.
- **Inferred** means the bytes follow from two static facts that have not
  been placed in one listing.
- **Unverified** means no listing or offline run settles it. Each such
  claim says what would settle it.

## Routes

`SetCurrentGuitar` (`0x10001326c`) clears both host flags, then searches
the port-pair name. A case-sensitive `Find` of `POD HD` sets byte `+0x60`.
A case-insensitive `FindNoCase` of `Helix` sets byte `+0x61`. Both can be
set. The direct Variax USB Interface route is the case where neither
substring is present. That last sentence is inferred from the two tests;
the function does not compare the string `Variax USB Interface`.

| Route | What the app changes | What it does not build |
| --- | --- | --- |
| Variax USB Interface, neither flag | One `SendSysexMessage` for every `SendMIDI` call. Program change status `C0`. Incoming status nibbles `B0` and `C0`, any channel. | No 512-byte slice and no VDI wrapper. |
| POD HD, flag `+0x60` | `SendMIDI` slices a message of at least 513 bytes into 512-byte pieces. Program change stays `C0`. Detection also requires guitar version `>= 0x0200006A` or it stores status 4. | The app does not build a VDI frame. How the POD splits the guitar link is unverified. |
| Helix, flag `+0x61` | Same 512-byte slice rule. Program change status `CF`. Incoming traffic must be exact `BF` or `CF`. If both flags are set, Helix wins the status choice because `ChangePreset` tests only `+0x61`. | Same VDI gap. The Helix flag does not add the POD HD version floor. That floor's name test is only `POD HD`. |

`SendMIDI` (`0x1000142ba`) uses one `SendSysexMessage` with a 2,000 ms
timeout when both flags are clear or the length is below `0x201`.
Otherwise each piece is at most `0x200` bytes, the same 2,000 ms timeout,
and `Sleep(5)` after every successful piece, including the last.
Identity does not use `SendMIDI`. A message shorter than 513 bytes is one
shot on every route. A captured USB trace would settle the packet size
under CoreMIDI and inside a POD HD or Helix.

## Envelope and nibble codec

Every guitar SysEx built by these functions is
`F0 00 01 0C 07 <device-id> <opcode> … F7`. The builders store the first
four bytes as the little-endian constant `0x0C0100F0`. On the success
path the device id is `0x05`, written at `GuitarComm+0x62` after MIDI
product `0x70005`. The failure path stores `0x7F` and does not send the
identity messages. Fixtures use `05`.

`VXWORDToNibbleized` (`0x100030049`) writes six bytes, low nibble first:
`out[i] = word & 0xF; word >>= 4`. `NibbleizedToVXWORD` (`0x100030066`)
is the inverse. Ghidra emitted an empty loop for the decoder; the Mach-O
bytes are a six-step shift by four. Unicorn executed both functions on 24
words, including `0`, `0x444`, `0xCC9`, `0xCCB`, `0x7FFFFF` and
`0xFFFFFF`. Each encoding matched the formula and decoded back to the
same 24 bits. That run is emulated. The rows are in
`research/jtv-wire-math.json`.

Examples, static once the codec is granted: `0x444` is
`04 04 04 00 00 00`, `0xCC9` is `09 0C 0C 00 00 00`, `0xCCB` is
`0B 0C 0C 00 00 00`, and `0x7FFFFF` is `0F 0F 0F 0F 0F 07`.

A full program is 1,092 words (`0x444`), 3,276 bytes, serialized as
6,552 nibbles (`0x1998`). `GetSysExSize` returns that 6,552.

## Level and pitch math

The bias doubles at `0x1000e9e70`, `0x1000e9e80`, `0x1000e9e90`,
`0x1000e9ea0` and `0x1000e9eb0`, and the double eight bytes after each,
are `+0.5` and `-0.5`. That is static from the file.

`GlobalStringLevelToFractionalVXWORD` (`0x10003046c`) calls `pow(10,
dB/20)`, clamps the float to `[-1, 1]`, then truncates
`clamped * 8388607 + bias` toward zero and keeps 24 bits. The bias is
`-0.5` when the clamped float is negative. `pow` of a finite dB is
non-negative, so that branch did not run for the samples below. The
original call is libSystem. This table is a `gcc -O0` translation linked
with this machine's libm. It is emulated, not Apple's math.

| dB | Word | Inverse through the same libm | Display after the host clamp |
| ---: | --- | ---: | --- |
| 0 | `7FFFFF` | 0 | 0 |
| -1 | `721482` | -0.99999970 | about -1 |
| -6 | `4026E6` | -6.00000143 | about -6 |
| -12 | `2026F3` | -11.99999905 | about -12 |
| -18 | `101D3F` | -18 exactly on this libm | -18 |
| -24 | `081385` | about -24 | 0, because it is outside [-18, 0] |
| +1 | `7FFFFF` | 0 | 0, because the gain clamps at 1 before the word is built |

The callback (`0x100013676`) keeps a converted level only when it is
inside [-18, 0]. Six zero nibbles skip `log10` and display 0. A computed
word of zero is replaced, before a `0x54` send, by
`0F 0F 0F 0F 0F 07`. None of the finite samples above encoded as zero.
Zero dB encodes as `7FFFFF`, which is those same six nibbles, so a 0 dB
send and a substituted zero word are the same bytes.

`PitchToFractionalVXWORD` divides semitones by 12, clamps to `[-1, 1]`,
and uses the same truncate-and-bias step. No `pow`. The instructions were
not executed; the formula was. Emulated: -12 semitones is `800001`,
-1 is `F55555`, 0 is `000000`, +1 is `0AAAAB`, and +12 and +24 are both
`7FFFFF`. Pickup gain multiplies the power by `0.0625` before the clamp.
Preset volume multiplies it by `0.5`. At 0 dB those words are `080000`
and `400000`. Executing the Mach-O against the original libSystem would
settle the float bits.

## Byte and timing contract

Program number is `(bank * 5 + slot) & 0x7F`. Banks and slots are
zero-based. The 12 by 5 grid stays in 0..59. `0x7F` on a read is the
edit-buffer selector, not a store slot.

| Operation | Outbound bytes | Wait |
| --- | --- | --- |
| Detect | No guitar SysEx in the scan itself. `OnDetectGuitars` sleeps 1,000 ms, scans USB MIDI with a 500 ms budget, scans OS MIDI with a 500 ms budget, sleeps 500 ms, then `SetCurrentGuitar(0)` when the connection list changed and scan status is 1. | Those four host waits. Static. |
| Select guitar | `F0 00 01 0C 07 05 2A 01 F7`, then `F0 00 01 0C 07 05 18 00 00 F7`. Both use `SendSysexMessage` with timeout 500, not `SendMIDI`. The `2A` result is ignored. The `18` wait runs only when that send returns non-negative. | 5,000 ms on event `+0x210`. No retry. |
| Program change | One MIDI event, status `C0`, or `CF` when the Helix flag is set. Data byte is the program. A third byte is written 0. No SysEx. | `Sleep(500)` after a non-negative send. No reply wait. |
| Read edit buffer or a stored slot, version `>= 0x0200006A` | Four 21-byte `21` messages. Edit buffer uses program `7F`. Slot uses the program number. Windows are bytes `000–332`, `333–665`, `666–998`, `999–CCB`. | Each message is one shot. The transfer waits 5,000 ms per message. No retry. |
| Read below that floor | One 9-byte `44`, program byte `7F` for the edit buffer or the program number for a slot. `RequestPresetForModels` always sends this `44` and has no version split. | Same 5,000 ms transfer wait. Firmware 2.23 has no `44` handler. |
| Checksum | `F0 00 01 0C 07 05 21 <program> 09 0C 0C 00 00 00 0B 0C 0C 00 00 00 F7` for slot 0. Range `CC9–CCB`. Below the floor the function sends nothing and returns `0x80000005`. | Send timeout 2,000 ms, then 5,000 ms on event `+0x240`. |
| Edit buffer upload | One `43`: count `04 04 04 00 00 00`, offset six zeros, 6,552 nibbles, `F7`. Total 6,572. Transfer type 0. | 5,000 ms for an 8-byte `71` or `66`. No `61`, no checksum, no 100 ms gap. |
| Store | The same `43` as transfer type 1. After a non-negative send and a wait that is not the timeout path, one 9-byte `61` and the program byte. Then the checksum read when the `61` event fires. | 5,000 ms after `43`, 5,000 ms after `61`, 5,000 ms for the checksum. One attempt each. |
| Global string set `54` | 44 bytes: opcode `54` and six words. | `SendMIDI` only. No reply wait. |
| Global string get `57` | `F0 00 01 0C 07 05 57 F7`. | 5,000 ms. The callback requires length `0x2C`. |
| Global string save `56` | `F0 00 01 0C 07 05 56 F7`. | No reply wait. Firmware 2.23 still sends `71`. |
| Knob tuning read `1B` | 9 bytes, selector `(index + 1) & 0x7F`. Transfer type 4. | 5,000 ms. Callback requires length `0x51` and copies `0x48` bytes from offset 8. |
| Knob tuning write `3D` | 81 bytes: opcode `3D`, selector, 72 bytes from `WB2AltTuning::ToSysEx`. Transfer type 3. | 5,000 ms for an 8-byte `3D`. An 8-byte `71` does not satisfy this type. |
| Live parameter, opcode other than `43` | `SendParam` builds one SysEx and calls `SendMIDI`. | `Sleep(500)`. No ACK wait. |
| Live parameter, opcode `43` | Queued as transfer type 5. | 5,000 ms for `71` or `66`. No extra 500 ms sleep. |
| Cancel | `AbortTransfers` sets `+0x1d8`, posts message `0x3EA`, and waits. | Up to 10,000 ms. No cancel opcode. |

There is no second send after a timeout or a `66`. Workbench 1.75's 100 ms
gap before `61` is not in this state machine.

### Identity and detection

The scan callback (`0x100015f94`) accepts a device only when
`(id & 0x7F0000) == 0x70000` and `id == 0x70005`. Otherwise it stores
status 3. A version below `0x01990070` stores status 2. A port name that
contains `POD HD` and a version below `0x0200006A` stores status 4.
`OnDetectGuitars` turns status 1..4 into the words at `0x1000e83a0`:
`00000000`, `80009011`, `8000900D`, `80009012`. Any other status becomes
`80009001`. The inventory maps `8000900D` to `EICG`, `80009011` to
`EICV` and `80009012` to `EHDU`. This pass read the words and did not
re-read that event switch. Version packing is the formula in the dispatch
page: 2.23 with no build is `0x02230000`, above both floors, so the
audited firmware takes the `21` read path. The `44` request remains
host-static for older firmware.

`JTVDetectCallback` stores `(char)param_4` at `+0x218` and fires `+0x210`.
It does not read the message length. `SysExCallback` uses its fourth
integer as the opcode, so the two callbacks do not document the same
meaning for that argument. The MIDI invoker that was read
(`0x1000a95ae`) only forwards the raw buffer. Which byte becomes
`param_4` is unverified. The 2.23 listing says selector 0 returns the
`Y:0757` configuration as the first byte after the header, with no echoed
`18`. Putting that byte in `param_4` is inferred until the invoker is
read. Device Info's model names for values 1, 2, 4, 5, 6 and 7 are in
the dispatch page.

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

For a three-byte unpacked range the callback stores the bytes
little-endian at `+0x248`: low 16 bits from the first two bytes, third
byte at `+0x24a`. That store is static. Whether those bytes are the
numeric 24-bit checksum or a reversed word is unverified against a
program image.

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

`SendEditBuffer` (`0x100014138`) and `SendPreset` (`0x1000143e6`) both
emit the 6,572-byte `43`. The edit-buffer transfer type is 0. The store
transfer type is 1. `CommitPresets` (`0x10000d038`) calls `SendPreset`
once per array element, with the notify flag set only on the last call.
On a non-negative result it posts app event `0x1B`. The event's integer
is the raw difference of the array end and begin pointers. The function
adds no SysEx of its own.

The synthetic all-zero body is SHA-256
`059fcf144e7b4b697696ce8d12634babe43847039a6ce8746a94088d2b07a16d`
and its header is `F0 00 01 0C 07 05 43 04 04 04 00 00 00 00 00 00 00 00`.
On a direct route that is one send. On POD HD or Helix it is 13 sends:
12 of 512 and a remainder of 428, with 5 ms after each, including after
the remainder. `6,144 + 428 = 6,572`.

`OnProcessXfers` (`0x100015adc`) then does the following for type 1.
The `43` wait is 5,000 ms. A timeout sets status `0x8000000A` and does
not send `61`. A `66` sets status `0x80007104` while the wait is still
satisfied, the status is negative, and `61` is not sent. A `71` leaves
status 0. Only then does the machine send
`F0 00 01 0C 07 <id> 61 <program> F7` and wait 5,000 ms. A timeout there
sets `0x8000000A` and skips the checksum. If the event fires, it calls
`GetPresetChecksum` even when that event was a `66`. A checksum failure
does not replace a status that is already 0, so an old firmware that
refuses the `21` read can still finish a store whose `61` returned `71`.
The 2.23 `61` handler replies `71` even when the slot or the trailer
keeps it from programming flash. An ACK is not proof the slot changed.

After any error the abort flag stops later transfers with status
`0x80000004`, and the flag is cleared when that drain finishes.
`AbortTransfers` (`0x100012e70`) sets the same flag and waits up to 10
seconds on event `+0x1e0`. The fire of that event was not in
`OnProcessXfers`. What releases the cancel wait is unverified.

Type 0 ignores a timeout only when a deferred program byte sits at
`+0x24c`. Otherwise a timeout is `0x8000000A`. Types 0, 1 and 5 accept
an 8-byte `71` as success and an 8-byte `66` as `0x80007104`. The
accepted frames are `F0 00 01 0C 07 <id> 71 F7` and the same with `66`.
The 2.23 reply helper emits a six-byte header, which matches that
length. It is still not a capture.

Type 2 completion calls `FromSysEx` on the 6,552 nibbles unless progress
is already 100. Failure `-0x7ffffff7` loads `DAT_10014bfa8`, names the
preset `?`, clears the modified flag and forces status 0. That default
image was not decoded.

### Live edits and dialogs

`SendParam` (`0x100013e2a`) sends the full edit buffer for BODY index 0.
For a positive PIFX index 0 it first sends `LoadPitchFXModelSysEx`,
which is opcode `43`, count `0x4E` (78 words) at offset `0x2AE`, then
sleeps 500 ms, then sends the generic parameter message. The 78 words
are preset data and are not invented in the fixture. The header plus
those words is 488 bytes, under the 513-byte slice threshold, so it is
one shot on every route.

Other opcode `43` builders queue type 5: pitch FX pitch is count 6 at
offset `0x2A8`; preset alt tuning is count 6 at offset `0x41C`; pitch FX
mix is count 12 at offset `0x2F0`. The fixture bodies use zero words,
which is emulated +0 semitones for the pitch builders and a zero scalar
for the mix. `SendStringLevels` sends opcode `7F`, subtype `05`, and six
scalar words, 45 bytes, and neither that function nor its preset setter
sleeps. `SendAltTunings` and the pitch FX senders queue type 5 when the
opcode is `43`, which those builders set.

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
from `ToSysEx`: six pitch words, then six name words. An empty name is
padded to 18 spaces before `StringToVXWORDArray`. The SIMD packing of
those spaces was not reduced, so the fixture does not include a name
body. The host accepts only an 8-byte `3D` for type 3. The 2.23 listing
says the reply is that 8-byte `3D`.

`PingGuitar` redetects with a 250 ms budget and sends no SysEx. If that
fails and the caller asked, it clears connections. `SleepMode` closes
or opens the host MIDI ports and sends no SysEx.

Incoming CC `4F` is ignored when `ignoreToneKnobFlag` is set; otherwise
the host applies `value / 127` to BODY index 5 and then clears the flag.
A program change while a transfer is queued is stored at `+0x24c` and
applied after the queue as `bank = byte / 5`, `slot = byte % 5`. With no
transfer, it is applied immediately and the flag is set so the next tone
CC is ignored once.

## Variax USB Interface below MIDI

This section is the standalone Windows x86 `L6SM.sys`, 39,296 bytes,
SHA-256 `b109c86093a54a33b8eff7f677053f3ca1960c3c304a137ed6ea776f4f17c5d7`,
image base `0x10000`. The earlier
[bridge record](variax-bridge-control-record.md) stopped at the IOCTL
buffer shape and left direction unresolved. The leaves `0x11708` and
`0x1181e` continue that shape into vendor control. The WBHD-bundled
`L6SM.sys` and both `L6SM64.sys` copies have different hashes and were
not instruction-compared. Do not treat this setup as their setup.
Do not copy PODxt Live endpoints `03/84` or `05/86` onto PID `0x534D`.

The constructor `0x11b24` registers endpoint address `0x01` and endpoint
address `0x82`, each with size argument `0x20`, and allocates a 512-byte
pool tagged `Wdm `. The two MIDI IOCTLs do not submit those pipes. Their
transfer type and payload are unverified.

Both IOCTLs build an URB whose function code is `0x17` and whose length
is `0x50`. `0x17` is the public constant
`URB_FUNCTION_VENDOR_DEVICE`. The direction field is 0 when setup bit 7
is clear, and 3 when it is set, because the caller also passes the
short-transfer flag. The numeric field is static. The WDK names are the
constants for those numbers.

IOCTL `0x222010` is host-to-device. The caller buffer is at least 16
bytes, the count at offset 2 is below 9, and the uint16 at offset 0 is
`wIndex`. Setup is `bmRequestType 0x40`, `bRequest 0x67`,
`wValue 0x0022`, `wLength = count`, data at buffer offset 3. A relative
timer of `-10,000,000` in 100 ns units is one second. The driver polls
until the status byte is not `0xFF`. Status `0xAA` becomes
`0xC0000001`.

IOCTL `0x22200c` first sends a zero-length host-to-device setup:
`0x40`, request `0x67`, `wValue 0x0021` with the count in the high byte,
`wIndex` the same uint16. After the same one-second poll it sends
device-to-host `0xC0`, request `0x67`, `wValue 0x0013`, `wIndex 0`,
`wLength = count`. A count of 0 is rewritten to 1 and the following
compare then skips that read.

The macOS app never calls these IOCTLs. It calls `SendSysexMessage`.
The macOS `Line6VariaxUSB.kext` plist is an AppleUSBMergeNub match for
VID `0x0E41` PID `0x534D` and has no endpoint table. Who splits a SysEx
message into 8-byte `0x222010` records is unverified. A Windows capture
of one short SysEx on PID `0x534D`, or an instruction compare of the
bundled driver, would settle the framing.

## Failure boundaries

- No guitar returns `0x80007000` from the send builders and
  `-0x7fff9000` from the checksum and string-level getters. Those are
  the same 32-bit pattern.
- Missing product `0x70005` during select returns `-0x7ffffff8`
  (`0x80000008`) and sends no `2A` or `18`.
- A timeout is `0x8000000A`. The machine does not resend and does not
  continue to `61` after a `43` timeout.
- `66` on the `43` stops the store before `61`. `66` on the `61` still
  attempts the checksum read, and the transfer stays failed.
- A short `1B` copy sets `-0x7fffffff`. A short `45` copy sets
  `0x80000001`. Those are the same bits. A `21` whose copy length
  differs from the reported length is dropped with no event.
- Version below `0x0200006A` skips the checksum send. The store can
  still succeed on `71`.
- After `61` has been sent, a timeout leaves the slot unknown. Firmware
  can ACK without programming. Read-back of `CC9–CCB` is the host's
  check, and it is one word, not the 1,092-word image.
- Cancel has no guitar opcode. Later queued work gets `0x80000004`.
  The 10 second wait's completion event was not located.
- `PingGuitar` and `SleepMode` move no guitar bytes. Closing the ports
  does not send `2A 00`.

## Offline reproduction

The nibble rows were produced by mapping the Mach-O `__TEXT` into
Unicorn and calling `0x100030049` and `0x100030066`. The level and pitch
rows were produced by compiling the decompiled casts with `gcc -O0 -lm`
on this machine. No USB, MIDI, audio, `/proc` or `/sys` access was used.
The private run log is `analysis/reports/505-jtv-wire-emulation.txt` in
the main checkout, outside this worktree. The original libSystem
`pow` and `log10` were not called. A factory preset was not copied into
the fixtures.

## What remains unverified

| Gap | What would settle it |
| --- | --- |
| Windows Workbench HD builds the same bytes as this Mach-O | Instruction compare of the stripped executable, or a logged send from that build |
| USB packets under macOS CoreMIDI, and VDI frames inside POD HD and Helix | A capture on that route. The app-level slice rule would still stand |
| Bundled and 64-bit `L6SM` use the same vendor setup | Compare those images with the `b109c860` leaves |
| Endpoint `0x01` / `0x82` transfer type and payload | The submit sites that use device offsets `+0x258` and `+0x26c` |
| Which SysEx byte `JTVDetectCallback` stores | The invoker that fills `param_4` |
| On-wire `21` reply, including checksum endianness | One captured 963-byte chunk, or a firmware trace of `P:0x39E8` compared with a known word |
| `44` / `45` on firmware 2.23 | Already absent in the dispatch. A capture can only confirm silence |
| Apple libm float bits for the dB words | Run the Mach-O functions with the original `pow` and `log10` |
| `StringToVXWORDArray` byte packing, and the `FromSysEx` default image | Reduce those two functions. The empty-name pad to 18 spaces is already static |
| The event that ends `AbortTransfers` | Find the `Fire` of `+0x1e0` |
| Rig timing, flash completion, and whether a `71` means the slot changed | An owner-run capture. This page does not authorize one |
