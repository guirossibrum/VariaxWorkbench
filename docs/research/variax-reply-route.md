# Variax reply size and stored-slot reads

Investigation for [#540](https://github.com/guirossibrum/VariaxWorkbench/issues/540)
(owner request 2026-12-01). No product code changed, and no device was opened.
Method lists, the MIDI-rate floor, and the shorter-window arithmetic are in
[the evidence note](../archive/variax-reply-route-evidence.md).

Labels: **static**, **measured**, **emulated**, **inferred**. A static or
emulated finding is not a device measurement.

A **request** is bytes the host sends. A **payload** is the guitar bytes
that request names. A **framed reply** is the guitar-to-host SysEx. A
framed reply that arrived is a demonstrated size and a lower bound for
that route and guitar. The cutoff stays unknown unless a measurement
locates it. A workflow default is the request an editor already sends.
An unknown reply limit stays unknown.

James Tyler Variax, Standard, and Shuriken are MIDI product `0x70005`.
The host table is original host behavior. It is not a working Tyler relay.

## The quiet window

**Measured.** Build 838, macOS, 2026-12-01: DSP bypass from 61.0 s to
77.8 s inside the library read (16.8 s).

**Static.** That bypass is Workbench 1.75 `RefreshBundle`, which this app
copies: a program change, two 32-word `0x3C` reads at words 851 and 883,
and `0x4C` around the sweep. `0x3C` reads working RAM
([Variax 3.10 dispatch](firmware-variax-dispatch.md)). The same methods
run for USB Interface mode 0 and PODxt mode 1. The quiet window is the
Variax procedure. The PODxt's part is the relay in front of it.

## Where each number comes from

| Number | Unit and direction | Source |
| --- | --- | --- |
| 21 | Host-to-guitar request. One `0x21` query. | **Static.** Recorded query `F0 00 01 0C 07 05 21 7F 00 00 00 00 00 00 02 03 03 00 00 00 F7`, 21 bytes ([wire note](../reference/jtv-wire-transactions.md#envelope-and-nibble-codec)). |
| 819 | Payload bytes named by that query. | **Static.** Inclusive ranges 0-818, 819-1637, 1638-2456, 2457-3275 ([JTV dispatch](firmware-jtv-dispatch.md) Q5). |
| 963 | Guitar-to-host framed reply for one 819-byte payload. | **Static and emulated.** 936 packed data bytes plus 27 frame bytes ([handler run](jtv-handler-emulation.md)). Not the query. Not an observed guitar reply. |
| 200 | Guitar-to-host framed reply for a 32-word `0x3C` (`8 + 6 * 32`). | **Measured** lower bound on PODxt Live 3.01 with Variax 3.10, and separately on one Variax 500 through the USB Interface ([#549](https://github.com/guirossibrum/VariaxWorkbench/issues/549#issuecomment-7416085190)). |
| 392 | Guitar-to-host size a 64-word `0x3C` would have (`8 + 6 * 64`). | **Measured** absence, two owner runs (#234). This does not establish the cutoff. |
| 6,561 | Guitar-to-host framed `0x45` (`3,276 * 2 + 9`). | **Static.** `REPLY_BYTES` in `slot_read.rs`. No complete reply is on record. |
| 6,566 | Host-to-guitar `0x43` (`13 + 1,092 * 6 + 1`). | **Static** formula and **measured** acceptance on the PODxt route (#176, [relay note](../reference/podxt-variax-relay.md)). |
| 6,572 | Host-to-guitar HD `0x43`, header included. | **Static.** [JTV dispatch](firmware-jtv-dispatch.md) Q4. |
| ~6.5 KB | Host-to-guitar `0x43`, count 1,092. | **Measured** on the Variax 500 USB Interface run. One bulk write timed out at 1 s. 256-byte chunks completed. This does not set inbound capacity. |
| 256 | Host-to-guitar send splitter. | **Static.** `SetSysexChunkSize` in mode 1, and in Mac `OpenL6HW` when the device name is "Variax USB Interface". Not a guitar-reply cap. |
| 32 | USB transfer slice. | **Static.** L6SM IOCTL `0x222008` / `0x222004`, endpoints `0x01` / `0x82` ([wire note](../reference/jtv-wire-transactions.md#variax-usb-interface-below-midi)). No message ceiling. |

HD's workflow default is four 21-byte queries, each naming 819 payload
bytes. The 963-byte figure is the framed reply those queries ask for.
The legacy workflow default is a program change plus two 32-word `0x3C`
queries. The 200-byte figure is the framed reply when that query
completes, and on the two rigs above it is an observed lower bound.

## 1. Where the 256-byte figure comes from

**Static.** The audited PODxt Live 3.01 image is the SHARC program. It
has no 200-byte or 256-byte device cap, and opcode `0x23` is not a
handler there ([PODxt dispatch](firmware-podxt-dispatch.md)). Host
opcode `03 23` is only `01` or `00`. Mode 0 does not send it. The #225
run had already sent `03 23 01` before the silent `0x44`.

**Measured**, PODxt Live 3.01 with Variax 3.10. A 200-byte framed reply
arrived. The 392-byte and 6,561-byte guitar-to-host reads returned
nothing (#234, #225), and the guitar answered a later check. The
catalogue's "about 256 bytes" names the untested span from 201 through
392. The cutoff stays unknown. The accepted 6,566-byte upload leaves
the miss on the guitar-to-host side of this relay.

## 2. What the USB Interface can carry

**Static.** L6SM slices transfers at 32 bytes and adds no SysEx ceiling.
No interface firmware image was found. Workbench HD's WinMM wait is host
send pacing: a 6,572-byte one-shot waits 4,382 ms
([evidence note](../archive/variax-reply-route-evidence.md)).

**Measured.** One Variax 500, USB Interface, macOS 27.2.1, plain libusb,
no Line 6 driver (#549). USB `0x0E41:0x534D`, OUT `0x01`, IN `0x82`,
header `F0 00 01 0C 07 00`. Firmware is unconfirmed. `0310` is a store
stamp. Guitar to host, the 200-byte framed `0x3C` reply is a lower bound
for this route and guitar. The report has no larger inbound SysEx and
no failed larger read. Host to guitar, the ~6.5 KB `0x43` does not set
inbound capacity and does not verify a 6,561-byte `0x45`. Product
`0x70005` is unmeasured. This project's adapter is untested
([Linux transport](../reference/linux-transport.md)).

## 3. Workbench 1.75 on the USB Interface

**Static.** `RequestDevicePatch` has no connection-mode test. Refresh
and Backup both use a program change plus two 32-word `0x3C` requests
and wait for a 200-byte framed reply. Mode 0 (hardware id 21325) does
not send `03 23`. Mode 1 does, and sets the send chunk to 256. The
macOS 1.75 CFR tree has no template whose first byte is 68, so 1.75
does not send `0x44` on either route. The method list is in the
evidence note.

## 4. Cost of `0x44`

**Static.** On firmware 3.10 a stored-slot `0x44` walks 3,276 flash
bytes, and the host decoder expects a 6,561-byte framed `0x45`. Index
`0x7F` on that opcode reads working RAM and does not set the flash-busy
pin. That index belongs to firmware 3.10 `0x44` only. The walk can stall
at `P:0x1241` if the host stops reading. The product library read is two
32-word replies. The Linux full-program capture reads 1,092 words as 35
chunks after the program change and does not authorize a restore.

**Inferred.** At 31,250 baud and 10 bits per byte, sixty framed `0x45`
replies are about 126 s of reply bytes, against 7.7 s for sixty metadata
pairs. The measured metadata wall on the PODxt route is 16.8 s. The
arithmetic is in the evidence note. A complete `0x45` would replace a
program change plus 35 replies for a raw image, and it is a poor
substitute for the 64 metadata words. Both are deviations wherever 1.75
switches presets. No complete `0x45` is on record.

## 5. Tyler reads and the host matrix

**Static and emulated.** On firmware 2.23, opcode `0x21` is a stored-slot
flash read at `0x040000 + (slot << 12) + start`. Selector `0x7F` is flash
slot `0x7F` and does not demonstrate a working-buffer read. HD labels
that selector as the edit buffer. There is no smaller opcode. Opcode
`0x44` has no handler: the emulation of `F0 00 01 0C 07 05 44 7F F7`
left the transmit ring empty. `0x3C` still reads working RAM, and HD's
read builders do not send it.

No owner run has put a Tyler, Standard, or Shuriken behind these boxes.

| Host | Host behavior | Working Tyler relay | Reply limit |
| --- | --- | --- | --- |
| Variax USB Interface | Port name misses `POD HD` and `Helix`, so HD one-shots each 21-byte query. **Inferred** for this product's name. Program change `C0`. No VDI header. | Not shown. #549 is member `00`, a Variax 500. | Unknown. Lower bound: 200-byte framed `0x3C` reply, guitar to host, that 500 only. |
| PODxt Live | Mode 1 chunks the host's own sends at 256 bytes. HD registers PID `0x4650` and would one-shot a PODxt-named port. The Pilot's Guide does not name PODxt Live. | Not shown for member `05`. Member `00` has the 200-byte framed reply. | Unknown. The failed 392-byte read does not set the cutoff. |
| POD HD500, HD500X, HD Pro, HD Pro X | One flag for PIDs `0x414D`, `0x4157`, `0x4159`, `0x415A` when the name contains `POD HD` (**inferred**). Outbound SysEx of 513 bytes or more is sliced at 512, then 5 ms. Program change `C0`. Version floor 2.00j. Firmware 2.23 passes. No VDI frame in the app. | Not shown. The HD500X Advanced Guide describes VDI. The Pilot's Guide names HD Pro and HD 500, not HD500X. | Unknown. The 512-byte slice is a host send split. |
| Helix, Helix LT, Helix Rack | Flag when the name contains `Helix`. Same 512-byte outbound slice. Program change `CF`. Incoming voice must be `BF` and `CF`. LT and Rack port names are unverified. | Not shown. | Unknown. No reply cap in the host. Same four 819-byte payload queries. |
| POD X3 Live | **Manual claim.** HD registers PID `0x414B`. Name tests miss "POD X3", so one-shot and `C0` are **inferred**. The MIDI book says it does not use USB for MIDI. The X3 image has no `F0 00 01 0C`. | Not shown. | Unknown. |
| Vetta II | **Manual claim.** 1.75's pair `03 0F` / `03 10` is the 300/600 editor on a non-Line-6 port. HD has no Vetta flag. | Not shown. | Unknown. |

## Design proposal

This proposal does not authorize an implementation, a device test, or a
parity deviation.

`RouteCaps` (`crates/line6-devices/src/session/route_caps.rs`) has no
reply limit and no stored-slot flag. The family hard-codes 32-word
spans. That hard coding is the legacy request on the PODxt routes and
on `LinuxVariaxUsbInterface` and `MacVariaxUsbInterface`. It is not a
measured cap.

Add three fields. The family reads the route, with no OS test and no
product-name test:

- `max_guitar_reply_bytes`: measured cutoff of guitar-to-host framed replies. Absent means unknown. Do not store 200, 963, or 6,561 here.
- `demonstrated_guitar_reply_bytes`: largest complete guitar-to-host framed reply on that route, with the guitar and the direction. A lower bound.
- `stored_slot_read`: app path only. `Untested` blocks that path and does not block a later experiment. `Available` only after an authorized experiment recorded one complete `0x45` on that route and the owner approved the deviation. `Unavailable` only if a measurement shows the route cannot return the reply. No route is `Available` or `Unavailable`.

The first `0x44` is not gated on an existing `0x45`. This issue grants neither authorization:

- An owner-run experiment may send `0x44` and record the result. It does not require a prior `0x45`.
- The app path may use `0x44` for a full image only after that recorded reply and the approved deviation. A complete `0x45` shows the route carried 6,561 framed-reply bytes. It does not measure the cutoff above that size.

Until then the library refresh stays a program change plus two 32-word
`0x3C` reads, and a full image stays 35 chunked `0x3C` reads. On
firmware 2.23 the read stays four 21-byte queries of 819 payload bytes
while the reply limit is absent. That choice does not treat 963 framed
bytes as a cap, and it does not shrink the payload to the 200-byte
lower bound.

| Route | Reply limit | Demonstrated framed reply | App-path `0x44` |
| --- | --- | --- | --- |
| `LinuxVariaxViaPodxtUsb`, `MacVariaxViaPodxtUsb` | Unknown. | 200 bytes, Variax 3.10, PODxt Live 3.01, guitar to host. | `Untested`. #225 returned no byte in 10 s. |
| `LinuxVariaxUsbInterface`, `MacVariaxUsbInterface` | Unknown. | 200 bytes, one Variax 500, guitar to host (#549). | `Untested`. No `0x45` on record. The #549 upload is host to guitar. |
| `LinuxPodxtRawMidi`, `MacUsbInterrupt`, `MacPodxtInterrupt` | None. These arms do not carry the Variax library read. | None. | None. |
| `Unspecified`, `LinuxUsbInterrupt`, `LinuxVariaxViaPodxtRawMidi`, `MacVariaxViaPodxtInterrupt`, `WindowsWinMm` | None. `UNSUPPORTED` today. | None. | None. |

POD HD and Helix would need `PodHdVdi` and `HelixVdi` from the
[Workbench HD design](../design/workbench-hd-design.md). X3 Live and
Vetta II stay without a class until a later issue has bytes. Firmware
2.23 is not offered `0x44`.

## Recommendation

Leave the reads unchanged.

1. Keep the 300/600 library read identical to Workbench 1.75 on both
   routes. The 200-byte framed reply is a lower bound. The cutoff stays
   unknown.
2. A later issue can add the three fields. This revision does not.
3. Keep the owner-run experiment and the app path separate, as the
   proposal states. This issue authorizes neither. On firmware 3.10
   the flash-busy pin is set during a stored-slot walk.
4. Keep `0x44` off the library refresh even after a complete `0x45`,
   unless the owner accepts that deviation. The full-image backup is
   the read that would benefit.
5. For firmware 2.23, keep `0x21` as a stored-slot flash read. While a
   reply limit is unknown, keep four queries of 819 payload bytes on
   the USB Interface, PODxt Live, POD HD, and Helix. Leave X3 Live and
   Vetta II with no declared cap.
