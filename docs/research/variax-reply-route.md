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
run already on record, or a community report cited with its route and
guitar), **emulated** (an offline firmware run, not a guitar), **inferred**
(arithmetic or a reading that fits those records and is not proven). A
static or emulated finding is not a device measurement. This investigation
opened no device. A reply that arrived is a demonstrated size. The cutoff
is a separate fact, and it stays unknown where no measurement locates it.
A workflow default is the request an editor already sends. It is not a
reply cap.

Revised after the 2026-12-06 review of `e6c131e2`. The corrections below
are the demonstrated-size wording, the firmware 2.23 `0x21` flash read,
the split between an unknown cap and the legacy and HD workflow defaults,
and the #549 USB Interface observation.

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
3.01 route with Variax 3.10, a 6,561-byte `0x45` did not arrive, so full
`0x44` reply support stays unverified. The next section records what did
arrive. That record does not locate a cutoff.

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

**Measured.** On this PODxt Live 3.01 and Variax 3.10 setup, 200 bytes is
the demonstrated guitar-to-host reply size. A 32-word `0x3C` of that size
arrived. The failed 392-byte read does not establish the cutoff. No request
between 201 and 392 bytes was tried. The missing 392-byte reply can still
be a size limit, a timing miss, or another cause those two runs do not
separate. The silent `0x44` can still be an opcode filter, a size limit,
or a request the guitar never saw. The catalogue's "about 256 bytes" names
that untested gap. It is not a constant in the SHARC image, and nothing in
that image shows a cutoff moving with a setting. The same `0x3C` handler
is the source of both the arrived 200-byte reply and the missing 392-byte
reply, which fits a size limit more closely than an opcode filter for
those two requests. It does not locate the cutoff. Outbound traffic of
6,566 bytes, the 16-byte USB packets, and the 256-byte host send chunk all
leave the missing reply unexplained: the failure is on the guitar-to-host
path of this relay.

The demonstrated size and the cutoff are separate facts. The cutoff on
this route stays unknown. A later reply above 200 bytes would raise the
demonstrated size. The 200-byte figure is also what Workbench 1.75 asks
for: two 32-word `0x3C` reads. That request is the legacy workflow
default. It is not a measured cap. The separate 200-byte observation on
a Variax 500 through the USB Interface is in the next section. It is a
different route and a different guitar.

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

**Measured**, one electric Variax 500 on the Variax USB Interface, reported
by Luca on
[#549](https://github.com/guirossibrum/VariaxWorkbench/issues/549#issuecomment-7416085190)
(2026-12-04). The host was macOS 27.2.1, plain libusb bulk transfers, and
no Line 6 driver. USB id `0x0E41:0x534D`, bulk OUT `0x01`, bulk IN `0x82`.
The header in that report is `F0 00 01 0C 07 00`. Installed firmware is
unconfirmed. The `0310` bytes in the buffer are a store stamp. This lane
did not repeat the run and does not attach the private dumps.

Guitar to host, on IN `0x82`: opcode `0x3C` with `page_words` 32. The reply
formula in the report is `8 + 6 * page_words` = 200 bytes, with the opcode
echoed at byte 6 and the data starting at byte 7. That is the page the
report says it uses. A reply of that size arrived, so 200 bytes is a
route-specific lower bound for this Variax 500 on the USB Interface. The
report does not describe a larger guitar-to-host SysEx, and it does not
describe a failed larger read. The cutoff on this route stays unknown.
This observation stays separate from the PODxt Live + Variax 3.10
demonstrated size above. The two setups share a reply length because both
used a 32-word `0x3C`. They do not share a measured cap.

Host to guitar, on OUT `0x01`: opcode `0x43`, count 1,092, about 6.5 KB.
One bulk write timed out at 1 s. The same buffer sent in 256-byte chunks
completed. That upload does not establish inbound capacity. It does not
verify a 6,561-byte `0x45`. Full `0x44` reply support on this route stays
unverified. The report does not send `0x44`.

No James Tyler, Standard, or Shuriken reply is in that report. Product
`0x70005` on this route stays unmeasured. The rate of either direction is
unknown.
[The Linux transport note](../reference/linux-transport.md) records this
project's own adapter as untested on hardware. Luca's report is one
Variax 500, not a run of this app.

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
working buffer and does not set the bit. That working-buffer index belongs
to firmware 3.10 opcode `0x44`. It does not describe Tyler opcode `0x21`,
which the later section records as a stored-slot flash read. A host that
stops reading stalls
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
from Workbench 1.75 wherever 1.75 switches presets. The cost applies only
on a route that returns a complete `0x45`. No such reply is on record.
Full `0x44` reply support stays unverified.

## James Tyler reads through every VDI host

Owner decision 2026-12-01, recorded on #540: James Tyler Variax, Variax
Standard, and Shuriken should connect through any VDI host, not only the
USB Interface. Workbench HD 2.15 is the editor that speaks to product
`0x70005`. Its guitar floor is `0x01990070` (1.99p). Firmware 2.23 with no
build or suffix packs to `0x02230000`, above that floor and above the
`0x0200006A` (2.00j) read split. **Static** from `L6Version::SetVersionNum`
and the 2.23 identity digits `0223`.

### What 2.23 can send in a small reply

**Static and emulated.** Opcode `0x21` on firmware 2.23 is a stored-slot
flash read. At or above `0x0200006A`, Workbench HD's workflow default is
four windows of that opcode. Each window is an inclusive byte range. The
four ranges are 0-818, 819-1637, 1638-2456, and 2457-3275. `P:0x3329`
clamps each endpoint to 3,275 and packs seven payload bytes into eight
MIDI bytes. An 819-byte window is 963 MIDI bytes: 936 packed bytes plus
27 bytes of frame (header, opcode, slot, start, end, extent `0xCCC`, and
`F7`). The handler reads `(end - start) + 1` flash bytes at
`0x040000 + (slot << 12) + start`. Selector `0x7F` addresses flash slot
`0x7F` (`0x0BF000`). Slot `0x7F` does not demonstrate a working-buffer
read. Workbench HD hardcodes program `0x7F` for the request it labels as
the edit buffer. That label is the host's. The guitar path is the flash
helper. The [#506 emulation](jtv-handler-emulation.md) returned the four
windows from bytes planted in that flash slot, a 7-byte probe of 35 MIDI
bytes, and the 3-byte checksum range `0xCC9`-`0xCCB` as eight packed data
bytes. The emulation left working RAM unread.

**Static.** There is no separate small-read opcode. The host chooses the
range. The 819-byte window is Workbench HD's workflow default, which is
the request HD already sends. It is not a measured device cap. The same
handler already serves the 3-byte checksum read. Opcode `0x44` has no
comparison in 2.23; the emulation sent `F0 00 01 0C 07 05 44 7F F7` and
the transmit ring stayed empty. Opcode `0x3C` reads a counted window of
the working buffer. A 32-word `0x3C` has the same 200-byte shape as on
firmware 3.10 (`1,092 × 6 + 8` = 6,560 for a full buffer). HD's read
builders do not send `0x3C`. A stored slot reaches that working buffer
through a program change. It does not reach it through `0x21`.

**Inferred**, and only if a later measurement shows a guitar-to-host cap
below 963 bytes. The arithmetic is not itself a cap, and it is not a
workflow default. A 147-byte payload is 195 bytes on the wire (21 groups
of 7). The next group is 203. A 196-byte payload is 251 on the wire. A
3,276-byte program is then 23 windows or 17 windows. Against HD's four
windows the extra cost is framing: 19 extra requests per preset, about
10 s more reply bytes across 60 presets at the MIDI-rate floor. Payload
packing stays 3,744 MIDI data bytes when each window is a multiple of 7.
Use that shorter window only where a measured cap sits below 963 bytes.
A failed larger read does not create that cap. A workflow default does
not create it either. The demonstrated 200-byte replies and the failed
392-byte read leave the cutoff unknown.

### Per-host table

No owner run in this repository has put a Tyler, Standard, or Shuriken
behind any of these boxes. "Relays JTV" is what the host editor, the
manual, or a firmware audit shows. The reply limit is unknown on every
host below. Two workflow defaults are easy to mistake for that limit.
The legacy default is Workbench 1.75's 32-word `0x3C`, a 200-byte reply
when the editor's request completes. The HD default is four 963-byte
`0x21` windows. A demonstrated reply is a guitar-to-host SysEx that
arrived. It is a lower bound for that route and that guitar.

| Host | Relays JTV traffic | Framing, status, chunking | Reply limit |
| --- | --- | --- | --- |
| Variax USB Interface | **Static** host path. Neither `POD HD` nor `Helix` is in the port name, so HD sends one SysEx per call. **Inferred** that this product's name misses both substrings. **Unmeasured** for product `0x70005`. One Variax 500 has a community report on this route (#549). | `F0 00 01 0C 07 <id> ... F7`. Success path id `05` for JTV. The #549 header used member `00`. Program change `C0`. Incoming voice `B0`/`C0`, any channel. No VDI header. L6SM submits 32-byte transfers and adds no message ceiling. | **Unknown.** HD workflow default: four 963-byte `0x21` windows, each sent as one SysEx, and a 6,572-byte `0x43` in one send. Legacy workflow default: the 32-word `0x3C`. **Measured** lower bound, guitar to host, one Variax 500: a 200-byte `0x3C` arrived (#549). The same report's ~6.5 KB `0x43`, sent host to guitar in 256-byte chunks, does not set inbound capacity. A complete `0x45` is unverified. |
| PODxt Live | **Measured** for Variax 3.10 family `07` member `00`: a 200-byte reply arrived; the 392-byte and 6,561-byte requests returned nothing on the recorded runs. **Unmeasured** for member `05`. HD registers USB PID `0x4650` and does not set the POD HD or Helix flag for a PODxt name. The Workbench HD Pilot's Guide does not name PODxt Live. | Workbench 1.75 mode 1 sends `03 23` and chunks its own sends at 256. That chunk is host-to-guitar. HD would one-shot the guitar SysEx. Guitar header stays family `07`. | **Unknown.** Demonstrated guitar-to-host size on Variax 3.10: 200 bytes. The failed 392-byte read does not establish the cutoff. Legacy workflow default: the 32-word `0x3C`. HD's 963-byte window is larger than every reply that has arrived on this setup. That comparison does not show that 963 bytes fails. A complete `0x45` is unverified. |
| POD HD500, HD500X, HD Pro, HD Pro X | **Static** one flag for PIDs `0x414D`, `0x4157`, `0x4159`, `0x415A`, when the port name contains `POD HD`. The name hit is **inferred** per product. The HD500X Advanced Guide describes JTV and first-generation Variax controls over VDI. The Pilot's Guide names HD Pro and HD 500, not HD500X. No device relay was opened. | Outbound SysEx of 513 bytes or more is sliced at 512, then 5 ms. Program change `C0`. Incoming voice `B0`/`C0`, any channel. The app builds no VDI frame. Guitar version must be at least 2.00j or detection stores status 4. Firmware 2.23 passes that compare. Framing inside the POD HD firmware was not in the HD executable. | **Unknown.** The 512-byte slice is a host send split. HD workflow default: four 963-byte `0x21` windows. That default is not a measured reply cap. The 6,572-byte upload HD slices is host to guitar. |
| Helix, Helix LT, Helix Rack | **Static** host flag when the port name contains `Helix`, case-insensitive. LT and Rack have no separate id. Whether those port names contain `Helix` is unverified. No device image was read. | Same 512-byte outbound slice. Program change `CF`. Incoming voice must be the bytes `BF` and `CF`. No extra version floor from this flag. The `0x21` versus `0x44` split still follows the guitar version, so 2.23 still uses `0x21`. No VDI header in the app. | **Unknown.** No reply cap was found in the host. HD workflow default on a Helix-named port: the same four 963-byte `0x21` windows. That default is not the cap. |
| POD X3 Live | **Manual claim**, not a capture. The Pilot's Guide names it as a VDI computer interface. HD registers USB PID `0x414B` as `kDevName_TNGLive`. The X3 firmware audit found the type `L6XTVariaxMIDISvcImpl` and no VDI opcode bytes. The image has no `F0 00 01 0C`. | HD's name tests miss "POD X3", so the host would one-shot guitar SysEx and use `C0`. **Inferred** from those tests. The MIDI controller book says POD X3 Live does not use USB for MIDI. The relay bytes inside the box were not recovered. | **Unknown.** No demonstrated guitar reply, and no workflow default measured on this box. |
| Vetta II | **Manual claim** in the same Pilot's Guide sentence. Combo and Head are not separate there. No Vetta firmware image and no Vetta USB PID were in the HD watch list that was read. | Workbench 1.75's Vetta pair is `03 0F` / `03 10`, for the 300/600 editor, on a port that is not Line 6 hardware. HD has no Vetta flag and no JTV framing for this box. | **Unknown.** No demonstrated guitar reply for product `0x70005`. |

### How the route capability uses the table

The reply limit is a property of the box. Both guitar families read it.
The opcode stays with the family. An unknown limit stays unknown. The
legacy workflow default and the HD workflow default are recorded beside
it, and neither one is written into the limit.

- Variax 300/600 keeps the legacy workflow default: a program change plus
  two 32-word `0x3C` reads. Opcode `0x44` waits until that route's
  stored-slot flag is `Available` and a measured cap admits 6,561. No
  route meets either condition. Full `0x44` reply support stays
  unverified.
- Tyler 2.23 uses opcode `0x21`, and that opcode is a stored-slot flash
  read. Slot `0x7F` does not demonstrate a working-buffer read. While the
  reply limit is unknown, the family keeps HD's four 963-byte windows.
  It does not shrink them to 147-byte windows because a 200-byte reply
  has arrived, and it does not treat 963 bytes as the cap. A shorter
  window waits for a measured cap below 963. Firmware 2.23 is not offered
  `0x44`. Opcode `0x3C` stays the working-buffer read.
- POD HD and Helix need the route classes already named in the
  [Workbench HD design](../design/workbench-hd-design.md) (`PodHdVdi`,
  `HelixVdi`). PODxt Live is the existing via-PODxt class. X3 Live and
  Vetta II get a class only when a later issue has bytes to declare.
  Until then their reply limit stays absent. The family does not copy
  the USB Interface lower bound or the HD window size into that absence.

The PODxt classes can record a demonstrated reply of 200 bytes for
Variax 3.10, family member `00`. They do not record a cutoff. Member
`05` has no demonstrated reply on that relay. Copying the 200-byte
observation onto a Tyler read would be **inferred**. The USB Interface
records its own lower bound, 200 bytes guitar to host on one Variax
500, and leaves the limit unknown. On every host whose limit is
unknown, a Tyler read keeps Workbench HD's four windows and a 300/600
read keeps the legacy 32-word `0x3C`. Both stay labelled untested on
hardware. Keeping a window does not turn it into a measured cap.

## 5. Design proposal

This section is a proposal. It does not authorize a route implementation,
a device test, or a parity deviation.

`RouteCaps` (`crates/line6-devices/src/session/route_caps.rs`) names
workflow support per `RouteClass`. It has no guitar-reply limit and no
stored-slot flag. The family hard-codes the 32-word spans. That hard
coding is the legacy workflow default on every current Variax route,
including `LinuxVariaxUsbInterface` and `MacVariaxUsbInterface`. It is
not a measured cap, and the PODxt observations do not become the USB
Interface cap by sharing the same request.

Add three fields, consumed by the Variax family with no OS test and no
product-name test:

- `max_guitar_reply_bytes`: set only when a cutoff has been measured.
  Absent means the limit is unknown. Absent also covers routes that do
  not carry Variax replies. A workflow default, a demonstrated reply,
  and a failed larger read all leave this field unset.
- `demonstrated_guitar_reply_bytes`: the largest complete guitar-to-host
  SysEx observed on that route, stored with the guitar identity and the
  direction. A lower bound. It does not authorize treating that size as
  a maximum, and it does not forbid a larger read.
- `stored_slot_read`: `Unavailable`, `Untested`, or `Available`.
  `Available` means an owner run on that route returned a complete
  `0x45`. `Unavailable` would mean a measurement showed that the route
  cannot return one. No current route is `Unavailable` or `Available`:
  the missing replies did not establish a cutoff, so full `0x44` reply
  support stays unverified and the field stays `Untested`.

The family then picks the method:

- A library refresh stays the program change plus two 32-word `0x3C`
  reads. That is the legacy workflow default. It does not depend on
  declaring a 200-byte cap.
- A full-program image uses one `0x44` per stored index only when
  `stored_slot_read` is `Available` and a measured cap admits 6,561.
  Otherwise it stays 35 chunked `0x3C` reads after the program change.
  No route qualifies today.
- The current-buffer metadata read stays two 32-word `0x3C` reads. On
  firmware 3.10, opcode `0x44` index `0x7F` reads the working buffer.
  That command is separate from Tyler `0x21`.
- Tyler 2.23 keeps four `0x21` windows while `max_guitar_reply_bytes`
  is absent. The USB Interface proposal does not declare 200 bytes in
  order to reconcile with those 963-byte windows. The two sizes are
  the legacy default and the HD default. The #549 200-byte reply is
  the guitar-to-host lower bound on one Variax 500. The #549 256-byte
  chunks are the host-to-guitar `0x43` upload.

Declaring the fields does not by itself send `0x44`. Replacing a
program-change read with `0x44` is a parity deviation, needs its own
owner approval, and ships labelled untested on hardware.

| Route | Reply limit | Demonstrated guitar-to-host reply | Stored-slot `0x44` |
| --- | --- | --- | --- |
| `LinuxVariaxViaPodxtUsb`, `MacVariaxViaPodxtUsb` | Unknown. Do not declare 200. The failed 392-byte read does not set the cutoff. | 200 bytes, Variax 3.10, PODxt Live 3.01. | `Untested`. One 6,561-byte request returned no byte in 10 s (#225). A complete `0x45` is unverified. |
| `LinuxVariaxUsbInterface`, `MacVariaxUsbInterface` | Unknown. Do not declare 200, and do not declare 963. | 200 bytes, one Variax 500, USB Interface, guitar to host (#549). A lower bound. | `Untested`. No `0x45` is on record. The #549 upload is host to guitar and does not verify one. |
| `LinuxPodxtRawMidi`, `MacUsbInterrupt`, `MacPodxtInterrupt` | None. These arms do not carry the Variax library read. | None | None |
| `Unspecified`, `LinuxUsbInterrupt`, `LinuxVariaxViaPodxtRawMidi`, `MacVariaxViaPodxtInterrupt`, `WindowsWinMm` | None. `UNSUPPORTED` today. | None | None |

PODxt routes stay on the 300/600 reads they use now. A later USB
Interface run that returns a complete `0x45` is what would set
`stored_slot_read` to `Available` on those two arms, and only for the
full-image read unless the owner also approves it for the library
refresh. Tyler 2.23 does not use that opcode. Its windows stay the HD
workflow default while the reply limit is unknown.

## Recommendation

Leave the reads unchanged. This note does not authorize a route
implementation, a device test, or a parity deviation.

1. Keep the 300/600 library read identical to Workbench 1.75 on the PODxt
   and on the USB Interface: program change, two 32-word `0x3C` reads, DSP
   bypass around the sweep. The quiet window is that procedure. Treat the
   200-byte figure as the demonstrated reply size of those reads. The
   cutoff stays unknown, so that figure does not decide whether `0x44`
   can replace the program change.
2. A later implementation issue can add the three `RouteCaps` fields and
   declare them as the table above. An unknown reply limit stays absent.
   A demonstrated size is stored with its route, guitar, and direction.
   A workflow default is not written into the cap. Family code reads the
   route. It does not grow an OS or box branch. This revision does not
   start that issue.
3. Keep full `0x44` reply support unverified on the PODxt and on the USB
   Interface. Send `0x44` only after an owner run returns a complete
   `0x45` and the owner approves the deviation. The USB Interface test,
   if approved later, is Workbench mode 0: no `03 23`. The driver slicer
   cannot answer it. The #549 host-to-guitar upload cannot answer it
   either. On firmware 3.10 the flash-busy pin is set during the walk.
4. Keep `0x44` off the library refresh even after a complete `0x45`,
   unless the owner separately accepts the deviation. **Inferred** at a
   MIDI-rate guitar, that read moves about 6.5 KB to obtain the 64
   metadata words and takes longer than the measured 16.8 s sweep. The
   full-image backup is the read that benefits, and only on a route
   whose measured cap admits 6,561 bytes.
5. For Tyler 2.23, keep opcode `0x21` as a stored-slot flash read. Slot
   `0x7F` does not demonstrate a working-buffer read. While a host's
   reply limit is unknown, keep HD's four 819-byte windows on the USB
   Interface, PODxt Live, POD HD, and Helix. Do not shrink the PODxt
   windows to 147 bytes to match the demonstrated 200-byte reply or the
   #549 lower bound. A shorter window waits for a measured cap below
   963 bytes. Keeping the four windows does not claim that a 963-byte
   reply has arrived. Do not send `0x44` to firmware 2.23. Leave X3
   Live and Vetta II with no declared cap until a later issue has relay
   bytes.

The earlier draft set the USB Interface limit to 200 bytes until a run
raised it, and it also kept the 963-byte HD windows on that route. Those
two figures are workflow defaults. The revised proposal leaves the USB
Interface reply limit unknown. Workbench 1.75 never sends `0x44` on
either route.
