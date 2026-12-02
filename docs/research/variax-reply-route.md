# Variax reply size and stored-slot reads

Investigation for [#540](https://github.com/guirossibrum/VariaxWorkbench/issues/540)
(owner request 2026-12-01). No product code changed, and no device was opened.
Relay opcode questions stay in the
[PODxt Live Variax relay note](../reference/podxt-variax-relay.md). Guitar
command behavior stays in
[the Variax 3.10 dispatch](firmware-variax-dispatch.md). The USB Interface
driver stays in
[the JTV and USB Interface wire note](../reference/jtv-wire-transactions.md).

Labels: **static** (source, disassembly, or host code), **measured** (an owner
run already on record), **emulated** (an offline firmware run, not a guitar),
**inferred** (arithmetic or a reading that fits those records and is not
proven). A static or emulated finding is not a device measurement.

James Tyler Variax, Variax Standard, and Shuriken are one MIDI product,
`0x70005`. The model byte from opcode `0x18` selects the name. It does not
select another preset length. The host table below is the same for all of
them.

## The quiet window

**Measured.** On Build 838, macOS, 2026-12-01, DSP bypass ran from 61.0 s to
77.8 s inside the library read (16.8 s). That matches the volume drop.

**Static.** The bypass is Workbench 1.75's Variax library procedure, which
this app copies. `RefreshBundle` calls `BeginPatchBlockGet`, then
`RequestDeviceBank` for each bank, then `EndPatchBlockGet`. The Variax
overrides of those begin and end calls send DSP bypass on and off (`0x4C`).
Each stored preset is a program change (`SendPC`) and then two `0x3C` reads
of 32 words at addresses 851 and 883. `0x3C` reads the working buffer in Y
memory. A stored preset reaches that buffer through the program change. The
same methods run when the port is the Variax USB Interface (mode 0, hardware
id 21325) and when it is the PODxt (mode 1). The read method does not consult
the connection mode.

The PODxt's part is the relay in front of that procedure. On the PODxt Live
3.01 route, the replies that would let opcode `0x44` skip the program change
did not arrive. That is the next section.

## 1. Where the 256-byte figure comes from

**Static.** The audited PODxt Live 3.01 image is the SHARC program. Host
opcode `0x23` has SHARC table word 0 and is not a handler in that image. The
identity prefix `F0 00 01 0C` and the ASCII revision `3.01` occur zero times
in the 1,048,576-byte image. Schematic sheets 1–4, the controller, and its
firmware are unknown. The USB-firmware catalog row is the empty `0.00`
placeholder. No 200-byte or 256-byte device cap was found in that image.
Region 5 stays an unidentified high-entropy payload.

**Static.** The 256-byte value in `L6MIDIJava` is a host send splitter.
`MIDIEngineBase::SetSysexChunkSize` stores the argument, and mode 1 `OnInit`
stores 256. `SendSysex` then hands the buffer across in pieces of at most
that size. The receive buffer allocated in `Init` is 131,072 bytes. A
6,561-byte reply fits in it. `OpenL6HW` also stores 256 when the Mac device
name is "Variax USB Interface". That store is the same send splitter.

**Static.** Host opcode `03 23` is sent only as `01` (large-buffer enable)
and `00` (disable). Mode 0 `OnInit` does not send `03 23` and does not call
`SetSysexChunkSize`. Mode 1 does both. The #225 run had already sent
`03 23 01` before the silent `0x44`.

**Measured**, PODxt Live 3.01 with Variax 3.10:

| Request | Expected reply | Result |
| --- | ---: | --- |
| `0x3C`, 32 words | 200 bytes | Arrives. Ordinary metadata read. |
| `0x3C`, 64 words | 392 bytes | No reply, two owner runs (#234, 2026-11-24). |
| `0x44` index `0x7F` | 6,561 bytes, opcode `0x45` | No byte within 10 s (#225, 2026-11-24). The guitar answered a later check. |
| `0x43` program, host to guitar | 6,566 bytes outbound | The guitar accepted it and the edit read back (#176). |

**Inferred.** A guitar-to-host ceiling somewhere above 200 bytes and at or
below 392 bytes fits the two `0x3C` results. The catalogue's "about 256
bytes" is that gap, rounded. It is not a constant in the SHARC image, and
nothing in that image shows the cutoff moving with a setting. The same
`0x3C` handler produces the 200-byte reply and the missing 392-byte reply,
so those two results follow a size limit more closely than an opcode filter.
The silent `0x44` can still be an opcode filter, a size limit, or a request
the guitar never saw. The run does not separate those. Outbound traffic of
6,566 bytes, the 16-byte USB packets, and the 256-byte host send chunk all
leave the missing reply unexplained: the failure is on the guitar-to-host
path of this relay.

The safe ceiling for this route is the largest reply that has arrived: 200
bytes. The exact cutoff remains unverified.

## 2. What the Variax USB Interface can carry

**Static.** `L6SM.sys` / `L6SM64.sys` (Workbench HD, Workbench 1.75, and
standalone Variax USB 1.0.7.2, both bitnesses) register endpoints `0x01` and
`0x82` for VID `0x0E41` PID `0x534D`. IOCTL `0x222008` submits the caller
buffer in chunks of `0x20`, with a final shorter chunk. IOCTL `0x222004`
starts a read of `0x20` and resubmits. The URB function is 9. The copy adds
no SysEx header and no USB-MIDI header. Within one bitness, the constructor,
IOCTL dispatch, slicer, and read start match in pseudocode. The Mac
`Line6VariaxUSB.kext` plist matches the same id and has no endpoint table.
The app's own adapter uses the same endpoints and a 32-byte packet
(`crates/line6-devices/src/transport/usb/variax_interface.rs`). A test write
of 70 bytes splits as 32, 32, and 6.

**Static.** That 32-byte chunk is how the driver submits one transfer. The
slicer has no message-size ceiling. No Variax USB Interface firmware image
was found. The PODxt USB-firmware placeholder is a different product.

**Measured.** Nothing on this route. The largest guitar reply it passes, and
the rate it passes it at, are unknown.
[The Linux transport note](../reference/linux-transport.md) already records
the route as untested on hardware.

**Static, and easy to misread as a reply time.** Workbench HD's WinMM send
waits `((length + 2) / 3) * 2` milliseconds after `midiOutLongMsg`. A
6,572-byte one-shot send waits 4,382 ms. That budget is host send pacing.
It is not a measured guitar reply.

## 3. Workbench 1.75 on the USB Interface

**Static.** Re-read of the macOS and Windows 1.75 CFR decompilations of
`L6VariaxPatchManager` and of the shared `L6PatchManager`:

- `RequestDevicePatch` takes a program change only when the bank and slot
  are both given. It then always sends two `0x3C` requests (`EB_REQ_MSG`
  begins at byte 60), 32 words each, starting at word 851. It waits up to
  2,500 ms for a reply of `32 × 6 + 8` = 200 bytes whose opcode byte is 60.
  The method has no connection-mode test.
- `RequestDeviceEditBuffer` calls that method with bank and slot −1, so the
  current buffer is read with no program change.
- `RefreshBundle` and `RequestBundle` (the Backup task) both call
  `RequestDeviceBank`. Backup is the same per-preset sequence.
- DSP bypass is the get-block wrapper above, and it does not read the mode.
- `OnCC` and `OnPC` return early only for mode 2 (Vetta). They do not change
  the read sequence for mode 0 or mode 1.
- Mode 0 and mode 1 differ at open and at poll. Mode 0 is the direct guitar
  session (hardware id 21325): no `03 23`. Mode 1 enables `03 23` and sets
  the send chunk to 256. Both still call `EnableVariaxMIDI` (`2A 01`).

**Static.** The electric device templates are `0x3C` (byte 60) and store
`0x61` (byte 97). A search of the macOS 1.75 CFR tree found no `new byte[]`
template beginning at 68. The relay note's conclusion stands: Workbench 1.75
does not send `0x44` on the USB Interface or through the PODxt. That is a
statement about this editor.

## 4. Cost of `0x44`

**Static.** A stored-slot `0x44` (any index other than `0x7F`) walks 3,276
flash bytes and replies with opcode `0x45`. The host decoder expects
`3,276 × 2 + 9` = 6,561 bytes (`REPLY_BYTES` in `slot_read.rs`). Those bytes
are the stored 1,092-word program, including the store stamp. The last 820
bytes of the 4,096-byte sector are not in the reply. The walk does not copy
the slot into the working buffer, and it does not erase or program flash.
It does set bit 4 of `Y:0xFFFF9D` for the walk, the same pins as a store.
Whether that pin activity is audible is unknown. Index `0x7F` reads the
working buffer and does not set the bit. A host that stops reading stalls
the guitar at `P:0x1241` with no deadline, and on a flash index the pin
stays set for that stall.

The library read in the product is two 32-word `0x3C` reads, 64 words in
total. It is not one 64-word read. The 64-word read is the #234 request
whose 392-byte reply did not arrive. The Linux full-program capture is
separate: `full_variax_offered` is Linux-only, and it reads 1,092 words as
35 chunks (`34 × 32` words plus one 4-word chunk) after the program change.
That is 2,100 replies for 60 presets. Each saved file is 3,276 bytes. The
capture does not authorize a restore.

**Inferred**, if the guitar still shifts replies at 31,250 baud and 10 bits
per byte (3,125 bytes/s). This rate is not a measurement. The USB Interface
may packetize faster once the bytes have left the guitar; that rate is
unknown, so the table is a MIDI-rate floor for the reply bytes alone.

| Transfer | Bytes | MIDI-rate time |
| --- | ---: | ---: |
| One 32-word `0x3C` reply | 200 | 64 ms |
| Two metadata replies, one preset | 400 | 128 ms |
| Sixty presets, metadata replies only | 24,000 | 7.7 s |
| One `0x45` slot reply | 6,561 | 2.10 s |
| Sixty `0x45` replies | 393,660 | 126 s |
| One preset, 35 chunk replies | 6,832 | 2.19 s |
| Sixty presets, chunk replies only | 409,920 | 131 s |

Request bytes and program changes add about a second to the metadata
column and about 15 s to the 2,100-request column (about 20 bytes per
`0x3C` request). **Measured** wall time for the metadata sweep on the
PODxt route is the 16.8 s bypass window, so host and relay overhead is about
as large as the reply bytes. The Rig Check catalogue states "About 4 minutes"
for the 60-preset full-program sweep (step 3.4), during which the sound
changes 60 times. That sentence is the catalogue's duration, not a new timing
log.

What a full raw backup would gain from `0x44` on a route that delivers
6,561 bytes: one reply per slot in place of a program change plus 35
replies; the playing preset stays put; the bytes are the flash image. It
would not add words. The chunked `0x3C` already returns all 1,092 program
words. Word 1 after a program-change reload matches the word the loader
copied. Shared math helpers called from that reload were not searched for a
later store into the image, so equality of every post-reload `0x3C` byte
with the `0x44` flash image is unknown.

At the MIDI-rate floor, sixty `0x45` replies take longer than today's
metadata refresh (16.8 s measured) and a similar reply-byte time to the
chunked full sweep. `0x44` is a poor substitute for the 64 metadata words.
It is a candidate substitute for the 35-chunk image, because it removes the
program change and the extra round trips. Both substitutions are deviations
from Workbench 1.75 wherever 1.75 switches presets.

## James Tyler reads through every VDI host

Owner decision 2026-12-01, recorded on #540: James Tyler Variax, Variax
Standard, and Shuriken should connect through any VDI host, not only the
USB Interface. Workbench HD 2.15 is the editor that speaks to product
`0x70005`. Its guitar floor is `0x01990070` (1.99p). Firmware 2.23 with no
build or suffix packs to `0x02230000`, above that floor and above the
`0x0200006A` (2.00j) read split. **Static** from `L6Version::SetVersionNum`
and the 2.23 identity digits `0223`.

### What 2.23 can send in a small reply

**Static and emulated.** At or above `0x0200006A`, Workbench HD reads a
program as four opcode `0x21` windows. Each window is an inclusive byte
range. The four ranges are 0–818, 819–1637, 1638–2456, and 2457–3275.
`P:0x3329` clamps each endpoint to 3,275 and packs seven payload bytes into
eight MIDI bytes. An 819-byte window is 963 MIDI bytes: 936 packed bytes
plus 27 bytes of frame (header, opcode, slot, start, end, extent `0xCCC`,
and `F7`). The handler reads `(end - start) + 1` flash bytes at
`0x040000 + (slot << 12) + start`. Selector `0x7F` is flash slot `0x7F` on
this path, not the working buffer. The [#506 emulation](jtv-handler-emulation.md)
returned those windows, a 7-byte probe of 35 MIDI bytes, and the 3-byte
checksum range `0xCC9`–`0xCCB` as eight packed data bytes.

**Static.** There is no separate small-read opcode. The host chooses the
range. The 819-byte window is Workbench HD's choice. The same handler
already serves the 3-byte checksum read. Opcode `0x44` has no comparison
in 2.23; the emulation sent `F0 00 01 0C 07 05 44 7F F7` and the transmit
ring stayed empty. Opcode `0x3C` still reads a counted window of the
working buffer. A 32-word `0x3C` is the same 200-byte shape as on firmware
3.10 (`1,092 × 6 + 8` = 6,560 for a full buffer). HD's read builders do
not send `0x3C`. A stored slot still reaches that buffer only through a
program change.

**Inferred.** A window that must fit in 200 MIDI bytes can carry 147
payload bytes (21 groups of 7, 195 bytes on the wire). The next group
makes 203. Fitting "about 256" allows 196 payload bytes (251 on the wire).
A 3,276-byte program is then 23 windows at the measured 200-byte ceiling,
or 17 at 256. The four 963-byte windows HD sends are above both. The extra
cost of 23 windows against four is framing and round trips: the payload
packing is the same 3,744 MIDI data bytes when each window is a multiple
of 7. At the MIDI-rate floor that is about 10 s more reply bytes across
60 presets, plus 19 extra requests per preset. It is the shape that can
use the PODxt route. It is not what HD sends today.

### Per-host table

No owner run in this repository has put a Tyler, Standard, or Shuriken
behind any of these boxes. "Relays JTV" is what the host editor, the
manual, or a firmware audit shows. The largest guitar reply is unknown
everywhere except the PODxt measurements, and those measurements are
Variax 300/600 replies.

| Host | Relays JTV traffic | Framing, status, chunking | Largest guitar reply |
| --- | --- | --- | --- |
| Variax USB Interface | **Static** host path. Neither `POD HD` nor `Helix` is in the port name, so HD sends one SysEx per call. **Inferred** that this product's name misses both substrings. **Unmeasured** on a guitar. | `F0 00 01 0C 07 <id> ... F7`. Success path id `05`. Program change `C0`. Incoming voice `B0`/`C0`, any channel. No VDI header. L6SM submits 32-byte transfers and adds no message ceiling. | **Unknown.** HD expects the 963-byte `0x21` window and the 6,572-byte `0x43` in one send. |
| PODxt Live | **Measured** for Variax 3.10 family `07` member `00`: 200-byte replies arrive; 392-byte and 6,561-byte replies do not. **Unmeasured** for member `05`. HD registers USB PID `0x4650` and does not set the POD HD or Helix flag for a PODxt name. The Workbench HD Pilot's Guide does not name PODxt Live. | Workbench 1.75 mode 1 sends `03 23` and chunks its own sends at 256. That chunk is host-to-guitar. HD would one-shot the guitar SysEx. Guitar header stays family `07`. | **Measured** ceiling for this box, on the 300/600 route: 200 bytes. **Inferred** that a 963-byte `0x21` window falls on the same guitar-to-host side as the missing 392-byte reply. A 147-byte `0x21` window is 195 bytes and fits that ceiling. |
| POD HD500, HD500X, HD Pro, HD Pro X | **Static** one flag for PIDs `0x414D`, `0x4157`, `0x4159`, `0x415A`, when the port name contains `POD HD`. The name hit is **inferred** per product. The HD500X Advanced Guide describes JTV and first-generation Variax controls over VDI. The Pilot's Guide names HD Pro and HD 500, not HD500X. No device relay was opened. | Outbound SysEx of 513 bytes or more is sliced at 512, then 5 ms. Program change `C0`. Incoming voice `B0`/`C0`, any channel. The app builds no VDI frame. Guitar version must be at least 2.00j or detection stores status 4. Firmware 2.23 passes that compare. Framing inside the POD HD firmware was not in the HD executable. | **Unknown.** The 512-byte slice is a host send split. It is not a measured reply cap. A 963-byte reply is one SysEx, larger than one slice and smaller than the 6,572-byte upload HD already slices. |
| Helix, Helix LT, Helix Rack | **Static** host flag when the port name contains `Helix`, case-insensitive. LT and Rack have no separate id. Whether those port names contain `Helix` is unverified. No device image was read. | Same 512-byte outbound slice. Program change `CF`. Incoming voice must be the bytes `BF` and `CF`. No extra version floor from this flag. The `0x21` versus `0x44` split still follows the guitar version, so 2.23 still uses `0x21`. No VDI header in the app. | **Unknown.** Same limit as the POD HD row: no reply cap was found in the host. |
| POD X3 Live | **Manual claim**, not a capture. The Pilot's Guide names it as a VDI computer interface. HD registers USB PID `0x414B` as `kDevName_TNGLive`. The X3 firmware audit found the type `L6XTVariaxMIDISvcImpl` and no VDI opcode bytes. The image has no `F0 00 01 0C`. | HD's name tests miss "POD X3", so the host would one-shot guitar SysEx and use `C0`. **Inferred** from those tests. The MIDI controller book says POD X3 Live does not use USB for MIDI. The relay bytes inside the box were not recovered. | **Unknown.** |
| Vetta II | **Manual claim** in the same Pilot's Guide sentence. Combo and Head are not separate there. No Vetta firmware image and no Vetta USB PID were in the HD watch list that was read. | Workbench 1.75's Vetta pair is `03 0F` / `03 10`, for the 300/600 editor, on a port that is not Line 6 hardware. HD has no Vetta flag and no JTV framing for this box. | **Unknown.** |

### How the route capability uses the table

`max_guitar_reply_bytes` is a property of the box. Both guitar families
read it. The opcode stays with the family.

- Variax 300/600 keeps the section 5 rule: 32-word `0x3C` while the ceiling
  is 200, and `0x44` only when that route's stored-slot flag is `Available`
  and the ceiling admits 6,561.
- Tyler 2.23 always uses `0x21` for a stored-slot or edit-buffer image.
  The route ceiling chooses the window. A ceiling that admits 963 uses
  HD's four 819-byte windows. A ceiling of 200 uses 147-byte windows. The
  3-byte checksum read already fits every ceiling in this table. `0x44` is
  not offered to 2.23. `0x3C` stays off this read unless a later decision
  asks for the working buffer.
- POD HD and Helix need the route classes already named in the Workbench HD
  design (`PodHdVdi`, `HelixVdi`). PODxt Live is the existing via-PODxt
  class. X3 Live and Vetta II get a class only when a later issue has
  bytes to declare. Until then they declare no ceiling that enables a
  larger read than the USB Interface row, and the family does not invent
  one.

Declaring 200 bytes on the PODxt classes for a Tyler read is **inferred**
from the 300/600 measurements. The first owner run with product `0x70005`
on that relay can raise or keep it. The other hosts stay `Untested`, and
on those the family keeps HD's four windows, labelled untested on hardware.
A smaller window where HD already uses four is a split of the same opcode.
It still ships untested until that host has a run.

## 5. Design proposal

`RouteCaps` (`crates/line6-devices/src/session/route_caps.rs`) names workflow
support per `RouteClass`. It has no guitar-reply ceiling and no stored-slot
flag. The family hard-codes the 32-word spans, so the PODxt ceiling also
binds the USB Interface routes (`LinuxVariaxUsbInterface`,
`MacVariaxUsbInterface`), which already advertise library refresh.

Add two capabilities, consumed by the Variax family with no OS test and no
product-name test:

- `max_guitar_reply_bytes`: the largest complete guitar SysEx this route may
  be asked for. Absent on routes that do not carry Variax replies.
- `stored_slot_read`: `Unavailable`, `Untested`, or `Available`. `Available`
  means an owner run on that route returned a complete `0x45`.

The family then picks the method:

- A library refresh stays the program change plus two 32-word `0x3C` reads
  while `stored_slot_read` is not `Available`. That is the Workbench 1.75
  procedure on every route.
- A full-program image uses one `0x44` per stored index only when
  `stored_slot_read` is `Available` and the ceiling admits 6,561. Otherwise
  it stays 35 chunked `0x3C` reads after the program change.
- The current-buffer metadata read stays two 32-word `0x3C` reads. Index
  `0x7F` is a full working-buffer image, not that metadata read.

Declaring the fields does not by itself send `0x44`. Replacing a
program-change read with `0x44` is a parity deviation, needs its own owner
approval, and ships labelled untested on hardware.

| Route | Ceiling to declare | Stored-slot read |
| --- | --- | --- |
| `LinuxVariaxViaPodxtUsb`, `MacVariaxViaPodxtUsb` | 200 bytes. **Measured** on the PODxt Live 3.01 relay. The same box on either OS. | `Unavailable` |
| `LinuxVariaxUsbInterface`, `MacVariaxUsbInterface` | 200 bytes until a run on this route raises it. **Static** evidence does not impose 200. | `Untested` |
| `LinuxPodxtRawMidi`, `MacUsbInterrupt`, `MacPodxtInterrupt` | None. These arms do not carry the Variax library read. | None |
| `Unspecified`, `LinuxUsbInterrupt`, `LinuxVariaxViaPodxtRawMidi`, `MacVariaxViaPodxtInterrupt`, `WindowsWinMm` | None. `UNSUPPORTED` today. | None |

PODxt routes stay on the 300/600 reads they use now. After a passing USB
Interface run, only those two route arms would be able to select `0x44`,
and only for the full-image read unless the owner also approves it for the
library refresh. Tyler 2.23 does not use that opcode. Its window size is
the same ceiling, as the host table above.

## Recommendation

Approve the capability, and leave the reads unchanged until a USB Interface
measurement exists.

1. Keep the 300/600 library read identical to Workbench 1.75 on the PODxt
   and on the USB Interface: program change, two 32-word `0x3C` reads, DSP
   bypass around the sweep. The quiet window is that procedure. The PODxt
   relay is why `0x44` cannot replace it on the PODxt route today.
2. In a later implementation issue, add the two `RouteCaps` fields and
   declare them as the table above. Family code reads the route. It does not
   grow an OS or box branch.
3. Do not send `0x44` on either route until the owner approves one owner-run
   test on the Variax USB Interface (Workbench mode 0: no `03 23`). A
   complete `0x45` on that run is what would set `stored_slot_read` to
   `Available` and raise that route's ceiling to 6,561. The driver slicer
   cannot answer that test.
4. Keep `0x44` off the library refresh even after that test, unless the owner
   separately accepts the deviation. **Inferred** at a MIDI-rate guitar, that
   read moves about 6.5 KB to obtain the 64 metadata words and takes longer
   than the measured 16.8 s sweep. The full-image backup is the read that
   benefits.
5. For Tyler 2.23, size the `0x21` window from that same ceiling. Keep HD's
   four 819-byte windows on the USB Interface, POD HD, and Helix while their
   reply cap is untested. On the PODxt classes, request 147-byte windows so
   each reply is 195 bytes. That split is the same opcode HD already sends.
   It is untested on hardware, and the 200-byte ceiling is inferred for
   product `0x70005`. Do not send `0x44` to firmware 2.23. Leave X3 Live and
   Vetta II without a ceiling until a later issue has relay bytes.

Reject sending `0x44` on the USB Interface now because the slicer has no
256-byte ceiling. No reply has been measured on that route, Workbench 1.75
never sends the opcode, and the flash-busy pin is set during the walk.
Reject hard-coding HD's four 963-byte windows for every host. On the PODxt
route those replies sit above the only measured guitar-to-host ceiling.
