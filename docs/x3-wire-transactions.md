# POD X3 host wire transactions

Research for [#509](https://github.com/guirossibrum/VariaxWorkbench/issues/509),
host half. GearBox 3.72 reaches POD X3, POD X3 Live, and POD X3 Pro through
driver property class `0x90000`. The driver wraps that buffer and submits
bulk OUT. This page is the host catalog: the bytes GearBox builds, the
driver frame, and the macOS comparison. Firmware receive-path emulation
waits for the handlers on [#502](https://github.com/guirossibrum/VariaxWorkbench/issues/502).
The framing already recorded there is
[firmware-x3-dispatch.md](firmware-x3-dispatch.md). This page does not
edit that file.

No device, USB, MIDI, or audio interface was opened. Vendor code was not
executed, natively or under emulation. The checks are reads of the local
images named below.

## Labels

- **Static** means the bytes, lengths, or waits were read from GearBox.exe,
  from the macOS GearBox Mach-O, or from a driver image named below.
  Ghidra 12.2 pseudocode is not original source. A claim marked PE or
  Mach-O was checked against those file bytes. A claim marked decompile
  was read from that pseudocode and was not re-executed.
- **Inferred** means the bytes follow from two static facts that are not
  one listing.
- **Unverified** means no listing settles it. Each such claim says what
  would settle it.

PODxt editor bytes (`03 71`, `03 73`, and the rest of that table) are not
X3 wire bytes. GearBox does not build `F0 00 01 0C` on the X3 branch.

## Images

| Image | SHA-256 | Role |
| --- | --- | --- |
| GearBox.exe 3.72, PE32, image base `0x400000` | `e643d4c497dd7030b55649b644550a4394ff78440bc06cef4513e3731f297d7d` | Windows host |
| GearBox Mach-O, 6,912,008 bytes | `40c6aee3d6e17cc7c40febabada2a411182d1cb3542f69f7d626bb33dd04178e` | macOS host |
| `L6PODX3LV.sys`, 32-bit | `7a08e3476565e5ce8e7d8dd194f6ceb5a592a1d1503b03b1747c25efe1dbb251` | Windows bulk frame |
| `L6PODX3LV64.sys` | `4e0b36ab8e8d0132705477e2ef38de4bf68e265c674cc5d15cc479d43ccfdfb4` | Not followed to a URB |
| Line6Audio fat Mach-O | `b7d58353a1411514ef2a84e71c6ab7a1277c315c4e21419d8f3b6baa95113a0b` | macOS bulk frame, i386 slice |

`scripts/map_x3_host_wire.py` re-reads the pinned immediates from these
files. The three product sys files of one word size are the same length.
The Live image is the one whose instructions were checked.

## Property buffer

The X3 editor message is a little-endian buffer. Its first dword is the
header. The second dword is the command. The rest is the argument.

**Static, both hosts.** The header is `0x400a0000` plus
`(byte_length / 4) - 1`, masked to 16 bits on macOS. A 12-byte buffer is
`0x400a0002`. A 20-byte buffer is `0x400a0004`. A 24-byte buffer is
`0x400a0005`. A 28-byte buffer is `0x400a0006`. One tone (`0x80c` bytes)
is `0x400a0202`. Both tones (`0x100c` bytes) are `0x400a0402`.

**Static.** The command dword is

```text
(opcode << 24) | (byte at property+4 << 8) | byte at property+12
```

Windows writes that as `(byte_at_4 | (opcode << 16)) << 8 | byte_at_12`.
macOS `FUN_00190bf2` writes `(opcode << 24) | (byte_at_4 << 8) | byte_at_12`.
Those are the same expression. The read path passes opcode 0, so its
command dword is only the two object bytes.

**Static, PE.** Connect `FUN_004bc3e0` pushes `3` into `FUN_004aa4b0`,
which stores that byte at property+4 (`movb` from the stack argument).
The same immediate `3` is the third argument of macOS `FUN_00190ac2`.
The device pointer is stored at property+0. The store `movl %ebp, 0xc(%esi)`
at `0x4bc425` writes the outer session, not property+12. Open does not
write property+12.

**Unverified** what value property+12 has at send time. No store of that
byte was found in the open path. The one fully constant command dword in
both applications is `0x20000300`, whose low byte is 0 and whose channel
byte is 3. That is the same formula with those two values filled in. It
is not a proof that every send has low byte 0. What would settle a
concrete packet is the constructor that first fills the property object,
or a captured buffer.

The send is one call. Windows `FUN_004a8f00(0x90000, 1, &buffer, &length)`
forwards those four values through vtable slot `0x10`. A null interface
pointer returns `0x80007008` and does not call. macOS `FUN_0018f46e`
takes the same class, the same `1`, and the same pointer and length.
**Static** in both decompiles. The `1` is not a retry count. No builder
calls the send twice.

## The one byte-exact buffer

Windows `FUN_00505a10` and macOS `FUN_0003ac94` store the same 20 bytes
when a global flag is nonzero. **Static.** The last dword is the caller's
argument.

```text
04 00 0A 40  00 03 00 20  00 00 00 00  07 00 00 00  AA AA AA AA
```

Opcode `0x20`, channel byte `0x03`, low byte `0x00`, then a zero dword,
then the constant `7`, then the argument. There is no wait. The constant
`7` is a field of this buffer. It is not a tuner opcode. The following
function, Windows `FUN_00505a70`, only enables UI parameter ids
`0x7e001061` through `0x7e001065`. It sends nothing.

## Operations

Times are the immediate passed to one wait after one send. "None" means
the builder returns the send status and does not wait. Failure
`0x8000900C` is the bit pattern of the decompile constant `-0x7fff6ff4`,
used when that wait is not signaled. `0x80007000` is a null device.
`0x80000002` is a rejected argument.

The channel byte and the low byte are the two object fields above. They
are written in the table as `CH` and `LO`. With the open value, `CH` is
`0x03`. `LO` stays unnamed.

| Operation | Opcode | Header | Bytes | Wait | Windows | macOS |
| --- | --- | --- | --- | --- | --- | --- |
| Stored or current read | `0x00` | `0x400a0002` | 12 | 500 ms | `FUN_004aa540` | `FUN_001913be` |
| Both tones, one buffer | `0x02` | `0x400a0402` | `0x100c` | 2000 ms | `FUN_004aa610` | `FUN_0019133e` |
| One tone | `0x04` | `0x400a0202` | `0x80c` | 500 ms | `FUN_004aa700` | `FUN_00191186` |
| Two values, send only if they differ | `0x12` | `0x400a0004` | 20 | none | `FUN_004aaa70` | `FUN_00190faa` |
| Boolean parameter | `0x13` | `0x400a0004` | 20 | none | `FUN_004aab40` | `FUN_00190f4a` |
| Parameter, sentinel value | `0x14` | `0x400a0004` | 20 | none | `FUN_004aac00` | `FUN_00190e8a` |
| Parameter, full value | `0x15` | `0x400a0006` | 28 | none | `FUN_004aac00` | `FUN_00190e8a` |
| Parameter, table encoding | `0x16` | `0x400a0005` | 24 | none | `FUN_004aad70` | `FUN_00190e2a` |
| Session command | `0x20` | `0x400a0004` | 20 | none | `FUN_004aae40` | `FUN_00190d86` |
| Session query | `0x21` | `0x400a0002` | 12 | 500 ms | `FUN_004aa910` | `FUN_00191012` |
| Slot select before a store | `0x27` | `0x400a0002` | 12 | none | `FUN_004aa890` | `FUN_00191146` |
| Firmware or version query | none | none | 4, class `0x10007` | none in the builder | `FUN_004a8f60` | `FUN_0018f4d8` |

### Identity

**Static.** Identity is not a property message. Windows `FUN_004bf090`
maps USB PID `0x414A` / `0x414B` / `0x414C` to product `0x000C0000` /
`0x000C0001` / `0x000C0002`. The INF names the same three PIDs under VID
`0x0E41`. The macOS product map is the one already cited in
[firmware-x3-dispatch.md](firmware-x3-dispatch.md) (`FUN_0002a286`).

### Connect and disconnect

**Static, PE** of `FUN_004bc3e0` and **static, decompile** of macOS
`FUN_00184fb6`.

1. If the session is already open, run disconnect first.
2. Open the property object at session+`0x10` with channel byte `3` and
   a null MIDI pointer. Both call sites pass `0` for that pointer, so
   connect does not install the `0xC0` / `0xB0` callback.
3. Session command `0`, value `0`. Opcode `0x20`. No wait.
4. Session query of command `3`. Opcode `0x21`, wait 500 ms. The second
   reply dword is kept at session+`0x10e0` on Windows. A failed query
   stores 0.

Disconnect, both hosts: session command `6` with value `0`, then one
wait of 5000 ms. **Static, PE:** `pushl $0x1388` at `0x4bc26b`, and
`FUN_00403460` reads that stack dword (`movl 0xc(%esp), %edx` at
`0x40348a`) and passes it to `FUN_004032b0`. macOS `FUN_00184f40` passes
`5000` into `FUN_0006dbae`. **Static, decompile.** The Windows callee
returns through `retl $0x4`, so the 5000 is consumed. Success is 0.
Failure is `0x80000000`.

### Session commands

Opcode `0x20` carries three dwords after the header: a flag, the command
id, and the value. The flag-0 wrapper is Windows `FUN_004aaf20` and macOS
`FUN_00190dd8`. The flag-1 wrapper is Windows `FUN_004aaef0` and macOS
`FUN_00190e00`. Opcode `0x21` queries one command id and waits 500 ms.
The reply path that completes it is opcode `0x22`, below.

| Id | Direction | Where | Name |
| --- | --- | --- | --- |
| 0 | write 0 | end of connect | **Static** immediate. Unnamed. |
| 1 | write, value is the argument inverted | Windows `0x4bb380`, macOS `FUN_00184abc` | **Static** immediate. Stores the original byte at session+`0x10d1` on success. Unnamed. |
| 2 | write through the flag-1 wrapper; a matching query | Windows `0x4bb360` and `0x4bb3d0`, macOS `FUN_00184a96` | **Static** immediate. Unnamed. |
| 3 | read at connect; write from the UI wrapper and from the store path | `FUN_004bbbf0`, `FUN_004bbbc0`, store below | **Static** immediate. Unnamed. |
| 6 | write 0 on disconnect; write 1 when the X3 product path is entered and 0 when it is left | `FUN_004bbb80` | **Inferred** session enable, from those two call directions. No string names it. |
| 7 | query | `FUN_004bbc20` | **Static** immediate. Unnamed. |
| 8 | query | `FUN_0051ac40` | **Static** immediate. Unnamed. |

What would name ids 0, 1, 2, 3, 7, and 8 is a string or a manual row tied
to that push, not the push itself.

### Tone read

Twelve bytes. Dwords: header `0x400a0002`, command with opcode 0, then the
slot. The host clears `0x1000` bytes, sends, waits 500 ms, and on success
copies `0x1000` bytes out. Bank read `FUN_0051b710` does this for each
occupied slot in `0`..`0x7f` (128 user slots). The current-buffer read
passes slot `0xffffffff` (`FUN_004bbba0`, and the read branch of the store
function). **Inferred** that `0xffffffff` means the edit buffer, because
it is outside `0`..`0x7f` and both hosts use it for that branch.
**Unverified** until a device reply shows which buffer moved.

The `0x1000` result is two `0x800` tones. Tone index 0 is the first half.
Tone index 1 is the half at `+0x800`. The 16-byte name is the start of
each half. After a bank read the host strips trailing `0x20` bytes in
those 16. That strip is local. It is not a message.

### Tone send

One tone is `0x80c` bytes: header, command with opcode `0x04`, the tone
index dword (`0` or `1`), then `0x800` tone bytes. Wait 500 ms.

Both tones are `0x100c` bytes: the same prefix with opcode `0x02` and one
slot dword, then `0x800` plus another `0x800`. Wait 2000 ms. The librarian
loop uses this form. The store path below uses two one-tone sends instead.

Before either send the host writes `0x20` over trailing zeros in each
16-byte name (`FUN_0051ad10`) and removes those spaces afterward
(`FUN_0051acf0`). macOS does the same loops inline in `FUN_001890da`.
**Static.** Local edits, not extra messages.

The live one-tone send (Windows around `0x4bc0a0`, macOS `FUN_001849a6`)
refuses the send, in this order: a guard field nonzero returns
`0x80000006`; a tone index above 1 returns `0x80000005`; a caller length
other than `0x1000` returns `0x80000002`; a zero flag returns 0 and sends
nothing; a first byte in `1`..`0x1f` returns `0x80000002`; a set byte at
session+9 returns 0. Otherwise, if a check returns nonzero and the
version dword is below `0x2000000`, it returns `0x8000a002` and does not
send. The version dword is the 4 bytes stored from class `0x10007`.
**Inferred** that the gate is a firmware floor, because that is the field
the version query writes. **Unverified** which of the four bytes is the
USB version and which is the flash version. What would settle it is the
formatter that prints those bytes with the "USB Firmware:" string.

On success of tone index 0 only, both hosts may hand a short MIDI buffer
to the optional pointer at property+`0x14`. The status bytes are `0xC0`
(one data byte, the program, and a zero) and `0xB0` (controller, value).
The tone byte at `0x35` selects the source offsets:

| Byte `0x35` | Program source | Control sources |
| --- | --- | --- |
| 0 | byte `0x28` minus 1, if that byte is nonzero | `0x4F` from byte `0x29` |
| 1 | byte `0x2a` minus 1, if nonzero | `0x4F` from `0x2b`, `0x50` from `0x2c` |
| 2 | byte `0x2d` minus 1, if nonzero | `0x4D` from `0x2e`, `0x4E` from `0x30`, `0x4F` from `0x2f` |

**Static** in both decompiles, including the `0x30` / `0x2f` order.
Connect passes a null pointer, so this callback does not run unless some
later call stored one. **Unverified** which later call stores it, and
whether the callback writes USB or a MIDI port. The MIDI book says POD X3
Live and Pro do not use USB for MIDI. That sentence is document text. It
is not this callback.

### Store

`FUN_0051c0a0` / macOS `FUN_001890da`, when the flag is 0 and the slot is
below `0x80` and the slot is occupied:

1. If the pre-check returns nonzero and the version dword is below
   `0x2000000`, return without sending. The live-send error
   `0x8000a002` is a different function. This store branch returns 0.
2. Opcode `0x27` with the slot. No wait.
3. Pad both names, as above.
4. Opcode `0x04`, index 0, first tone. Wait 500 ms. Stop if that status
   is negative.
5. Opcode `0x04`, index 1, second tone. Wait 500 ms.
6. If record byte `0x59` differs from record byte `0x859`, session
   command `3` with value 1 when byte `0x59` is 0, else 0. Those record
   bytes are tone offset `0x55` in each half. **Static** comparison.
   **Unverified** name. It is a candidate for the Dual Tone lock only
   because the two tones are compared. Do not treat it as CC 67.
7. Strip the padded spaces.

When the flag is nonzero the same function reads slot `0xffffffff` into
the first half and strips both names. It does not send opcode `0x27` or
`0x04`.

### Parameter edits

These are the messages with a tone index that must be 0 or 1. An index
above 1 returns `0x80000002` and sends nothing.

- Opcode `0x12`: three dwords, index and two values. If the two values
  are equal the function returns 0 and sends nothing.
- Opcode `0x13`: index, a parameter id, and 1 or 0. If the id is
  `0x30000`, both hosts send a second message with id `0x30001` and the
  same boolean. **Static.**
- Opcode `0x14` when one value dword equals `0x3f200000`: index, an id,
  and one value. The sentinel itself is not copied into the buffer.
- Opcode `0x15` otherwise: five dwords. Header `0x400a0006`, length 28.
- Opcode `0x16` when the id is one of `0x10000`, `0x2000d`, `0x2000e`,
  `0x2000f`, `0x30001`, or `0x30003` (macOS `FUN_00183dc8` returns a
  table for those and no others). Four dwords. Header `0x400a0005`,
  length 24.

**Static** shapes. The Windows call sites of `0x12` through `0x16` are
not named by the decompiler, so this pass did not place each pushed
argument beside the macOS call at `FUN_00184674`. The builders put the
index first and apply the same `0x3f200000` test. **Inferred** that the
remaining dwords are the same fields. What would settle the order is the
push list at the Windows call.

### Firmware query

Class `0x10007`, not `0x90000`. Four bytes, no `0x400a` header.
`FUN_0051aee0` opens the property object and then calls
`FUN_004a8f60(0x10007, 0, 0, 0, &out, 4)`. macOS `FUN_001876f8` is the
same sequence through `FUN_0018f4d8`. The four bytes are stored at
session+`0x200`, which is the dword the send gate compares with
`0x2000000`. The `*.x3m` header also takes these four bytes. That layout
is already in [firmware-x3-dispatch.md](firmware-x3-dispatch.md). This
class is not shown to be VDI.

### Dual Tone, folders, setups, tuner, Variax

**Dual Tone.** The wire distinction is tone index 0 then index 1, two
`0x800` halves, and the UI strings `Tone 1 Only`, `Tone 2 Only`, and
`Both Tones` stored next to each other at GearBox.exe file `0x214510`.
**Static** strings and indexes. There is no separate Dual Tone opcode.
Command `3` on a store is the unnamed comparison above.

**Folders.** The USB bank read is the 128-slot user sweep. No builder
takes a folder id `0x03`..`0x0b`. The Advanced Guide folder sizes are
document text in the dispatch page, not a host message found here.
**Unverified** as wire. What would settle a folder message is a builder
whose argument is one of those bank ids.

**Setups.** No X3 builder stores the PODxt setup opcode. The Windows
string `|FX Setups` is a file-dialog filter in `FUN_00523a70`, not a
property buffer. **Unverified** whether a setup is anything other than
the two tones already in the `0x1000` record.

**Tuner.** GearBox.exe contains the label `Tuner` at file `0x207544` and
the resource token `l6tuner`. Neither is an argument of a `0x90000`
builder. The constant `7` in the 20-byte buffer is the field shown above.
**Unverified** as wire. What would settle it is a call from that UI into
`FUN_004a8f00` or `FUN_00190bf2`.

**Variax / VDI.** No VDI opcode is built. The model ids `0x020b000c`
through `0x020b000e` are product ids, not this buffer. The optional
`0xC0` / `0xB0` bytes are the MIDI callback above. A case-insensitive
search for `vdi` in GearBox.exe hits `L6DrvDiag`, which is a different
word.

## Reply and acknowledgement

The driver delivers the property buffer to a host callback. Windows
`LAB_004aa440` and macOS `FUN_001918ee` keep the message only when the
channel argument equals the byte at property+4 and another argument
equals `0x0A`. A zero length is dropped. **Static.**

The first dword of what remains is split. Its top byte is the reply
opcode. Byte 1 must be `0x40` or the handler returns. The low byte is
compared with property+12 by the cases that complete a wait. Byte 2 of
that dword is not passed on. **Static** in macOS `FUN_0019147e` and
Windows `FUN_004aa010`.

The waiters preset the status dword at property+`0x1c` to `0x80000000`.
These reply opcodes write that status and wake the wait:

| Reply opcode | What the host does |
| --- | --- |
| `0x01` | If the low byte matches and the remaining count is `0x400` dwords, copy `0x1000` bytes to property+`0x20`, set status 0, and wake. This is the read completion. |
| `0x03` | If the low byte matches and the count is 1, status is 0 when the dword is 0 and `0x80000000` when it is not, then wake. Any other count sets `0x80000002` and wakes. |
| `0x22` | If the low byte matches and the count is 3, store dword 0 and dword 2 at the query result and set status 0, then wake. This is the session-query completion. |

A wrong length on `0x01` or `0x22` also sets `0x80000002` and wakes.
Reply opcodes `0x02`, `0x04`, and `0x05` through `0x10`, `0x17` through
`0x1f`, `0x21`, and `0x23` are empty cases: they do not wake the wait.
Opcodes `0x11` through `0x16`, `0x20`, `0x24`, `0x25`, `0x26`, and `0x27`
call back into the application with 0 to 5 dwords and do not wake the
wait. The vtable slot numbers differ between Windows and macOS. The
dword counts match. **Static.**

**Inferred.** A one-tone or both-tone send waits, but reply opcode `0x04`
and `0x02` do not complete that wait. The completion that carries only
success or failure is reply `0x03`. **Unverified** which opcode the
device actually returns. What would settle it is a captured reply or the
firmware handler.

`FUN_004032b0` calls `WaitForSingleObjectEx` with the timeout and the
alertable flag set. Return 0 (signaled) is success. Return `0x102`
(timeout), `0x80` (abandoned), or `0xffffffff` is failure. Any other
code waits again with the same timeout. **Static, decompile.** That loop
is another wait, not another USB send. No builder retransmits.

## Driver framing

The property buffer is wrapped before it is a USB transfer. Both drivers
do this, then cut the wrapper into 64-byte bulk OUT pieces. The endpoint
address is not an immediate in either checked image.

### Record

**Static** for the stores named here. A property buffer of `0xFC` bytes
or fewer is one record. Byte 0 is the length. Byte 2 is `0x01`. The
property bytes start at offset 4. Windows `0x7693a` is `movb $1, 2(%ecx)`
and `0x76946` is `movb %al, (%ecx)`. The macOS i386 slice has
`movb $1, 2(%esi)` at slice offset `0x36533`, which is Ghidra `0x36213`
plus the `0x320` file delta already recorded for this `MH_OBJECT`.

A longer buffer starts with byte 0 = `0xFC` and byte 2 = `0x01`, and
further records sit `0x100` bytes apart with byte 2 = `0x04`. The
instruction sites are in the dispatch page (`0x362af` on macOS, `0x76982`
and `0x769ae` on Windows). A stored tone is `0x80c` bytes, so it takes
the long form. **Inferred** record count from that rule:
`0x80c` is eight records of `0xFC` (`0x7e0`) plus a `0x2c` tail, nine
records. This pass did not execute the builder.

Bytes 1 and 3 of a record have no store in those instructions.
**Unverified** what the device requires there.

### Bulk transfer

**Static, PE, `L6PODX3LV.sys`.** `0x6f9c9` is `shrl $6`. `0x6f9dc` stores
`0x40`. `0x6f9e8` is `andl $0x3f`. A zero remainder is skipped. Each piece
is a transfer descriptor. At `0x79389` the function word is the immediate
`9`. At `0x79390` the size word is the immediate `0x48`. The pipe handle
at offset `0x10` is loaded from the feature object (`0x79396`). It is not
an endpoint constant. When the direction byte is 0, `xor %ecx, %ecx` at
`0x79379` leaves the flag dword at offset `0x14` as 0. The caller from
the chunk loop pushes `0`.

Function code `9` is `URB_FUNCTION_BULK_OR_INTERRUPT_TRANSFER` in the
Windows driver kit. **Inferred** name for that immediate.

The 32-bit class compare `cmpl $0x90000` is at `0x24ca9`. The path from
there to this descriptor is the one in the dispatch page: two feature
objects, slots `0x80` and `0xd0`, both ending at `0x6f94e`. **Unverified**
which of those two objects is POD X3 Live. The same page has the macOS
path from `OnSendMessage` through `BuildL6MTFFromSPSI` to
`bulkpipecomm::DoWrite`, chunks of `0x40`, and `FindNextPipe` for type 2
direction 1 then type 2 direction 0. Type 2 and those directions are the
IOUSB bulk IN and bulk OUT constants. **Inferred** names. This pass
re-checked the macOS byte-2 store and did not re-walk every macOS call.

`L6PODX3LV64.sys` contains the dword `0x90000` eleven times. The 32-bit
virtual addresses are not the same instructions in that file.
**Unverified** from its class compare down to a URB. What would settle it
is that walk. The desktop and Pro 32-bit images were not given a second
instruction walk. They are separate files of the same length as the Live
32-bit image.

### Endpoint

A search of the six `L6PODX3*.sys` images for a 7-byte USB endpoint
descriptor with bulk attributes found none. The endpoint number is chosen
at `FindNextPipe` / from the pipe handle, not from an immediate.
**Unverified.** What would settle it is the device configuration
descriptor, or the instruction that stores the endpoint address into the
pipe object.

## Failure boundaries

| Condition | Result | Sends? |
| --- | --- | --- |
| Null device | `0x80007000` | no |
| Null interface | `0x80007008` | no |
| Tone index greater than 1, on `0x12`..`0x16` | `0x80000002` | no |
| Opcode `0x12` with equal values | 0 | no |
| Live send, bad index / length / first byte | `0x80000005` or `0x80000002` or `0x80000006` | no |
| Version dword below `0x2000000` on the live send | `0x8000a002` | no |
| Same floor on the store branch | 0 | no |
| macOS buffer longer than `0x100c` | `0x80000001` | no |
| Wait not signaled | `0x8000900C` | already sent once |
| Reply length does not match | `0x80000002`, and the wait is woken | already sent once |

## Offline reproduction

From a checkout that can see the main tree's ignored `analysis/`:

```sh
python3 scripts/map_x3_host_wire.py
```

The script checks the SHA-256 values in the table above and the pinned
instruction bytes: the 5000 ms push, channel `3`, commands `1`, `2`, and
`6`, the Windows `movb $1` at record byte 2, the `0x40` chunk, the URB
words `9` and `0x48`, and the macOS `movb $1` at slice offset `0x36533`.
It also requires the dwords `0x400a0004` and `0x20000300` in both GearBox
images. It does not execute those images.

`research/x3-host-messages.json` is the same operation list: addresses,
opcodes, lengths, waits, and failure codes. It has no tone payload.

## What remains unverified

- Property+12 at send time, and therefore the low byte of every command
  dword except the constant `0x20000300` buffer.
- Bytes 1 and 3 of an MTF record.
- The bulk endpoint address, and which Windows feature object is Live.
- The 64-bit Windows path from class `0x90000` to a URB.
- Which reply opcode completes a tone send. The host wakes a waiter from
  reply `0x01`, `0x03`, and `0x22` only.
- Names for session command ids 0, 1, 2, 3, 7, and 8.
- The Windows push list for opcodes `0x12` through `0x16`, next to the
  macOS call.
- A USB message for a factory folder, a setup, a tuner, or VDI. None of
  those operations is one of the builders above.
- The firmware handler that consumes this buffer. That is the deferred
  half of #509 and stays with #502.
