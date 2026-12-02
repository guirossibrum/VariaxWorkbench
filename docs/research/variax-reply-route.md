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
run already on record), **inferred** (arithmetic or a reading that fits those
records and is not proven). A static finding is not a device measurement.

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

PODxt routes stay on the reads they use now. After a passing USB Interface
run, only those two route arms would be able to select `0x44`, and only for
the full-image read unless the owner also approves it for the library
refresh.

## Recommendation

Approve the capability, and leave the reads unchanged until a USB Interface
measurement exists.

1. Keep the library read identical to Workbench 1.75 on the PODxt and on the
   USB Interface: program change, two 32-word `0x3C` reads, DSP bypass around
   the sweep. The quiet window is that procedure. The PODxt relay is why
   `0x44` cannot replace it on the PODxt route today.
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

Reject sending `0x44` on the USB Interface now because the slicer has no
256-byte ceiling. No reply has been measured on that route, Workbench 1.75
never sends the opcode, and the flash-busy pin is set during the walk.
