# POD X3 host wire transactions

Research for [#509](https://github.com/guirossibrum/VariaxWorkbench/issues/509),
host half. GearBox 3.72 reaches POD X3, POD X3 Live, and POD X3 Pro through
driver property class `0x90000`. The driver wraps that buffer and submits
bulk OUT. This page is the host catalog: the bytes GearBox builds, the
driver frame, and the macOS comparison. Firmware receive-path emulation
waits for the handlers on [#502](https://github.com/guirossibrum/VariaxWorkbench/issues/502).
The framing already recorded there is
[firmware-x3-dispatch.md](../research/firmware-x3-dispatch.md). This page does not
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
| `L6PODX3LV64.sys`, PE32+, image base `0x10000` | `4e0b36ab8e8d0132705477e2ef38de4bf68e265c674cc5d15cc479d43ccfdfb4` | 64-bit Windows bulk frame |
| Line6Audio fat Mach-O | `b7d58353a1411514ef2a84e71c6ab7a1277c315c4e21419d8f3b6baa95113a0b` | macOS bulk frame, i386 slice |

`scripts/map_x3_host_wire.py` re-reads the pinned immediates from these
files. The three product sys files of one word size are the same length.
The Live 32-bit image and the 64-bit image are the ones whose
instructions were checked. The desktop and Pro 32-bit images were not
given a second instruction walk.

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

**Static, PE.** The low byte is assigned once, by the property
constructor `FUN_004a9f60`, from a process-wide counter. At `0x4a9f99`
the bytes are `a0 34 07 64 00` (`movb 0x640734, %al`). At `0x4a9f9e`
they are `88 46 0c` (`movb %al, 0xc(%esi)`). At `0x4a9fa2` `incb %al`,
and at `0x4a9fab` `movb %al, 0x640734`. Those are the only two
references to `0x640734` in GearBox.exe. The file byte at that address
is `01`. The constructor also zeroes property+0, the byte at +4, and the
dwords at +8, +0x10, and +0x14. It does not write them again.

The only calls of `FUN_004a9f60` are the session constructor
`FUN_004bc7b0` (`leal 0x10(%esi)` at `0x4bc7df`, call at `0x4bc7fd`) and
the librarian constructor `FUN_0051ad60` (`leal 0x204(%esi)`, call at
`0x51ad90`). The session constructor's only caller is the CRT
initializer at `0x5a2ba0` (`movl $0x6a7e28, %ecx`, bytes
`b9 28 7e 6a 00`). The librarian is a later heap object (`FUN_0051c560`
allocates `0x12c0` bytes and calls `FUN_0051cb70`, which calls
`FUN_0051ad60`). It is not in the CRT init table.

**Static, Mach-O.** macOS `FUN_0019086c` does the same assignment on a
byte pointer: `movzbl 0x2e4c00, %eax` at `0x1908a1`, `movb %al, 0xc(%ebx)`
at `0x1908a8` (`88 43 0c`), `addb $1, %al`, `movb %al, 0x2e4c00` at
`0x1908ad`. The dword at VA `0x2e4c00` is `01 00 00 00` in the i386
slice, at slice offset `0x2e3c00`. The session constructor
`FUN_0018580e` calls this on `param_1+4` (byte offset `0x10`). Its only
caller is the `__StaticInit` stub at `0x1fddf2`. No earlier static
initializer constructs a property object.

**Inferred** from that construction order. The editor session is the
first property object, so the low byte it sends is `0x01`. Open has
already stored channel `0x03`. Every editor command dword built from
the property object is `(opcode << 24) | 0x301`. Little-endian command
bytes are `01 03 00` and then the opcode. A read (opcode 0) is
`01 03 00 00`. The absolute address of that session byte, VA `0x6a7e44`,
occurs nowhere in GearBox.exe. A later property object receives the next
counter value. This pass did not prove that only one librarian is
constructed, so a librarian packet's low byte is 1 plus how many
property objects were constructed before it. It is `0x02` when the
session is the only earlier one.

The constant 20-byte buffer is not built from the property object. Its
command dword stays the immediate `0x20000300`, low byte 0. Two other
`movb %al, 0xc(%esi)` sites, at `0x402b72` and `0x40365a`, do not
reference `0x640734`. They are not this constructor.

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

The channel byte and the low byte are the two object fields above. With
the open value and the session's constructor value, an editor command
is `(opcode << 24) | 0x301`. The constant 20-byte buffer is the
exception, command dword `0x20000300`.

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
[firmware-x3-dispatch.md](../research/firmware-x3-dispatch.md) (`FUN_0002a286`).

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
| 0 | write 0 | end of connect | **Static** immediate. No string in the caller names it. |
| 1 | write, value is the argument inverted | Windows `0x4bb380`, macOS `FUN_00184abc` | **Static** immediate. Stores the original byte at session+`0x10d1` on success. No string names it. |
| 2 | write through the flag-1 wrapper; a matching query | Windows `0x4bb360` and `0x4bb3d0`, macOS `FUN_00184a96` | **Static** immediate. No string names it. |
| 3 | read at connect; write from the UI wrapper and from the store path; one more query | `FUN_004bbbf0`, `FUN_004bbbc0`, store below, and `0x4bc75d` | **Static** immediate. The site at `0x4bc750` is `push $3` into the query wrapper `FUN_004aa9f0`. It runs when a dword compares equal to `0x3f20001e` (`cmpl` at `0x4bc741`) and stores the result at session+`0x10e0`. No string names it. |
| 6 | write 0 on disconnect; write 1 when the X3 product path is entered and 0 when it is left | `FUN_004bbb80`, called from `0x496417` and `0x4964c9` | **Inferred** session enable, from those two call directions. No string names it. |
| 7 | query | `FUN_004bbc20`, called from `0x505d87` | **Static** immediate. The caller sits next to the constant 20-byte buffer. No string names the id. |
| 8 | query | `FUN_0051ac40`, called from `0x51db26` | **Static** immediate. No string names it. |

The direct calls of the query wrapper `FUN_004aa9f0` are `0x4bbbce`
(command 3), `0x4bbc30` (command 7), `0x4bc486` (command 3 at connect),
`0x4bc75d` (command 3 again), and `0x51ac5a` (command 8). None of those
callers is a new id. What would name ids 0, 1, 2, 3, 6, 7, and 8 is a
string or a manual row tied to that push. The push itself does not
carry a name.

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
4. Opcode `0x04`, index 0, first tone. A nonnegative immediate send is
   followed by a wait of up to 500 ms. A negative result skips index 1
   and continues at the comparison in step 6.
5. Otherwise opcode `0x04`, index 1, second tone. A nonnegative immediate
   send is followed by a wait of up to 500 ms. The path continues at
   step 6 even if this result is negative.
6. If record byte `0x59` differs from record byte `0x859`, session
   command `3` with value 1 when byte `0x59` is 0, else 0. Those record
   bytes are tone offset `0x55` in each half. **Static** comparison.
   **Unverified** name. It is a candidate for the Dual Tone lock only
   because the two tones are compared. Do not treat it as CC 67.
7. Strip the padded spaces.

**Static, Windows PE and macOS i386 Mach-O.** Windows tests the first
result at `0x51c169`–`0x51c175` and, on failure, jumps to the comparison
at `0x51c18f`; the second call at `0x51c17c` also reaches that comparison.
macOS tests the first result at `0x1891ff`–`0x189208`, conditionally calls
index 1 at `0x18928d`, and reaches the comparison at `0x18920a` after
either result. The unequal-byte branch calls command 3 at `0x51c1a6` or
`0x18922d`. The one-tone builders return on a negative immediate send;
otherwise the wait limit is 500 ms (Windows `0x4aa79d`–`0x4aa7aa`, macOS
`0x1911da`–`0x1911f3`). These are pinned instruction paths, not observed
device traffic or verified reply timing.

The store uses the librarian property object. Its channel and counter byte
are object inputs; the first editor-session `0x301` inference above is not
a universal librarian value.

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

**Static, PE, beside the macOS caller.** The Windows sites have no
decompile file. The listing is the evidence. `ret $0xc` is three stack
arguments and `ret $0x10` is four. The last push is the first argument.
`ecx` is the property object at session+`0x10`.

Opcode `0x12`, caller `0x4baf70`, `ret $0xc`. After the prologue `%ebp`
is argument 0, `%ebx` is argument 1, and `%edi` is argument 2. The call
at `0x4bafab` pushes `%edi`, `%ebx`, `%ebp`. The builder
`FUN_004aaa70` therefore receives index, argument 1, argument 2. macOS
`FUN_00184372` tail-calls `FUN_00190faa` with the object, the index, and
the caller's third and fourth arguments. Same three fields.

Opcode `0x13`, caller `0x4bafd0`, `ret $0xc`. Argument 0 is the index,
argument 1 is the id (`%ebx`), and argument 2 is the boolean byte. The
call at `0x4bb020` pushes the boolean as 0 or 1, then the id, then the
index. If the id is `0x30000` (`cmpl` at `0x4bb02b`), the call at
`0x4bb040` pushes the same boolean, the immediate `0x30001`, and the
same index. macOS `FUN_001843ec` does the same second call.

Opcode `0x14`, `0x15`, and `0x16` share the caller at `0x4bc020`,
`ret $0x10`. Argument 0 is the index (`%edi`), argument 1 is `%ebx`,
argument 2 is the next dword, and argument 3 is a pointer.
`FUN_004ea840(argument 1)` chooses the path. Nonzero takes opcode
`0x16`: `FUN_004bbe70` consumes argument 2 (`ret $4`) and the call at
`0x4bc07f` pushes that return value, then the index, over the two
pushes of `argument 3[1]` and `argument 3[0]`. The builder
`FUN_004aad70` receives index, encoded value, `argument 3[0]`,
`argument 3[1]`. Zero takes `FUN_004aac00` at `0x4bc08f`, which is also
pushed the original argument 1 and the index, so its five arguments are
index, argument 1, argument 2, `argument 3[0]`, `argument 3[1]`.

The builders then store those arguments in this order. **Static, PE.**

| Opcode | Dwords after the command | Where |
| --- | --- | --- |
| `0x14` | index, argument 1, `argument 3[1]` | `0x4aac99`, `0x4aac6e`, `0x4aac9d`. Argument 2 is the `0x3f200000` test at `0x4aac28` and is not stored. `argument 3[0]` is not stored. |
| `0x15` | index, argument 1, `argument 3[0]`, argument 2, `argument 3[1]` | `0x4aad3d`, `0x4aad04`, `0x4aad41`, `0x4aad14`, `0x4aad45` |
| `0x16` | index, `argument 3[0]`, encoded argument 2, `argument 3[1]` | `0x4aae15`, `0x4aadea`, `0x4aae19`, `0x4aae1d` |

macOS `FUN_00184674` calls `FUN_00183dc8` on `param_3`. A zero return
calls `FUN_00190e8a(object, index, param_3, param_4, *param_5, param_5[1])`.
A nonzero return encodes `param_4` with `FUN_001844a6` and calls
`FUN_00190e2a(object, index, encoded, *param_5, param_5[1])`.
`FUN_00190e8a` stores, for opcode `0x14`, index, `param_3`, `param_5[1]`,
and for opcode `0x15`, index, `param_3`, `*param_5`, `param_4`,
`param_5[1]`. `FUN_00190e2a` stores index, `*param_5`, the encoded value,
`param_5[1]`. **Static, decompile.** Those orders match the PE stores
when Windows argument 1 is macOS `param_3`, Windows argument 2 is macOS
`param_4`, and Windows argument 3 is macOS `param_5`. The Windows id
test is `FUN_004ea840(argument 1)`, and the encoded dword is argument 2.
The macOS id test is `param_3`, and the encoded dword is `param_4`.

**Static, Mach-O.** `FUN_00184674` is the only caller of those two
builders. Its call of `FUN_00190e8a` is at `0x184726`. Its call of
`FUN_00190e2a` is at `0x1846f1`. Opcode `0x12` reaches `FUN_00190faa`
by the jump at `0x1843e6`. Opcode `0x13` is the two calls at `0x18445a`
and `0x184484`.

### Firmware query

Class `0x10007`, not `0x90000`. Four bytes, no `0x400a` header.
`FUN_0051aee0` opens the property object and then calls
`FUN_004a8f60(0x10007, 0, 0, 0, &out, 4)`. macOS `FUN_001876f8` is the
same sequence through `FUN_0018f4d8`. The four bytes are stored at
session+`0x200`, which is the dword the send gate compares with
`0x2000000`. The `*.x3m` header also takes these four bytes. That layout
is already in [firmware-x3-dispatch.md](../research/firmware-x3-dispatch.md). This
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
**Unverified** as wire.

**Other property calls.** Every direct call of the Windows send helper
`FUN_004a8f00` is one of the builders in the table, the constant 20-byte
buffer at `0x505a65`, or `FUN_004bb110` at `0x4bb179`. That last call
passes class `0x4000e` and one float. It is not class `0x90000`. The
eight direct calls of the class-read helper `FUN_004a8f60` are class
`0x10007` at `0x4bae96`, `0x4bf4f4`, `0x51af2b`, and `0x51e76b`; class
`0x4000f` at `0x4bb09b`; class `0x40001` at `0x53823d` and `0x53826d`;
and class `0x30004` at `0x53828f`. **Static** immediates in the 16 bytes
before each call. Those other classes are not X3 editor opcodes. What
would still be missing is a builder that writes a `0x400a` buffer
without calling `FUN_004a8f00`. No such call turned up in this pass. A
factory folder, a setup, a tuner, or VDI is not among these calls.

**Static, Mach-O.** The macOS send helper `FUN_0018f46e` has three
direct calls: the constant 20-byte buffer at `0x3acf6`, class `0x4000e`
at `0x1847eb` (`movl $0x4000e` at `0x1847dd`), and the shared builder at
`0x190cde` (`movl $0x90000` at `0x190cce`). The eight direct calls of
the class-read helper `FUN_0018f4d8` use the same classes: `0x40001` at
`0x3de78` and `0x3deb1`, `0x30004` at `0x3deee`, `0x4000f` at
`0x185753`, and `0x10007` at `0x17b914`, `0x185598`, `0x187779`, and
`0x18b86a`. The call at `0x187779` stores the four bytes at
session+`0x200`. None of those immediates is class `0x90000`.

**Variax / VDI.** The X3 Advanced Guide describes selecting the Variax
input for Tone 1 or 2 and enabling or disabling Global Control on the X3
Live itself ([guide summary](../research/firmware-x3-dispatch.md#what-the-manuals-say)).
That does not establish a GearBox action or host transaction. The bounded
host-builder search above found no VDI opcode; it does not exclude a builder
that bypasses the checked helpers. Model ids `0x020b000c` through
`0x020b000e` are product ids. The optional `0xC0` / `0xB0` callback is not
tied to the guide action or VDI; both traced connect calls pass a null
callback. The `vdi` search hit `L6DrvDiag`, a different word. Resume with
an original GearBox action-to-builder and X3 Live route call chain, or an
attributable historical action-correlated host trace and receiver contract.
A source-backed scope decision is needed if the action is only on-device.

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
objects, slots `0x80` and `0xd0`, both ending at `0x6f94e`. Which of
those two 32-bit objects is Live stays the open question on that page.
The same
page has the macOS path from `OnSendMessage` through
`BuildL6MTFFromSPSI` to `bulkpipecomm::DoWrite`, chunks of `0x40`, and
`FindNextPipe` for type 2 direction 1 then type 2 direction 0. Type 2
and those directions are the IOUSB bulk IN and bulk OUT constants.
**Inferred** names. This pass re-checked the macOS byte-2 store and did
not re-walk every macOS call.

### 64-bit Windows

**Static, PE32+, `L6PODX3LV64.sys`.** `llvm-objdump` addresses below are
virtual addresses. The Ghidra tree for this image uses a different base,
so the walk is the listing, not those function-file addresses.

The class dispatcher starts at `0x2b540`. The class is in `%ecx`. A
class above `0x40004` jumps to the subtraction chain at `0x2b86c`. The
`je` after `subl $0x1fffe` at `0x2b8a7` is taken when that subtraction
yields zero. Working the fall-through subtractions backwards
(`0x40006`, then `3`, `2`, `3`, `0x1fff6`, `0xfffe`, then `0x1fffe`)
gives original class `0x90000`. That branch is `0x2b8fe`. It loads the
object at `this+0x600`, the caller's buffer, and the caller's length,
and calls vtable slot `0x100` (`callq *0x100(%rax)` at `0x2b90f`). The
next two results of the same chain are class `0xa0000` at slot `0x110`
and class `0xb0000` at slot `0x120`.

Slot `0x100` is `0x90040` on two feature vtables.

| Vtable | Installed at | Slot `0x1a0` | Pipe pointer | Id words compared |
| --- | --- | --- | --- | --- |
| `0xa5a80` | `0x82662` | `0x82c08` | `this+0x21e8` | `0x414A`, `0x414B`, `0x414C`, and also `0x414D`, `0x4159`, `0x4156` |
| `0xa5ca0` | `0x8312e` | `0x83a08` | `this+0x2510` | `0x4149`, `0x4155` |

The first three id words are the X3 PIDs in the host map above. The
compares read a word at `r8+0x6f0648`. **Inferred** that the `0xa5a80`
object is the one used for those three products, because those are the
same three numbers. The store of that object into dispatcher `+0x600`
was not followed. The `0x4149` and `0x4155` object is a second
`0x90000` path. Which products those two words are is **unverified**.

**Static, PE32+.** The construction path at `0x15ae9` allocates a
`0x2208`-byte feature object. It initializes object+`0x21e8` to zero,
installs vtable `0xa5a80` and stores the object at owner+`0x6f08f8`.
Vtable slot `0x10` is `0x82698`: it stores its second argument at
feature+`0x21e8`, stores its third at +`0x21f0`, and compares the word at
the third argument+`0x6f0648` with the X3 product IDs. The slot `0x1a0`
thunk at `0x82c08` later loads feature+`0x21e8` for the chunker.

A caller at `0x18964` loads owner+`0x6f08f8` and calls slot `0x10`
with a zero second argument and the owner as third argument; this call
therefore does not establish a selected pipe. A separate call at `0x1779b`
passes owner+`0x6f08f8` to `0x2c8e0`, which stores it at its own +`0x130`.
Those instructions do not establish the nonzero initializer caller, the
selected pipe record, or installation into dispatcher+`0x600`. The latter
field is zeroed at `0x2a00c`; that is not an installation of the feature.
The construction branch and virtual calls still need to be connected for
an attributable X3 Live instance.

Both slot-`0x1a0` functions jump to `0x88d50`. `0x90040` computes the
frame size as `length + 4 * (length / 0xfc) + 4`, using magic
`0x4104105` and `shrl $7`, allocates that many bytes with
`ExAllocatePool` (import at `0xa03c8`), and calls the framer at
`0x8fb6c`. `ExAllocatePool` is not a zeroing allocator. The framer
stores `1` at byte 2 (`movb $1, 2(%rdx)` at `0x8fb98`, bytes
`c6 42 02 01`) and copies the property bytes to offset 4 (`leaq 4(%rdx)`
at `0x8fb9c`). A long buffer sets byte 0 to `0xfc`, then steps `0x100`
and stores `4` at byte 2 (`movb $4, 2(%rbx)` at `0x8fc1d`). The short
tail uses the same byte-0 formula as the 32-bit builder: `((index + 1) << 2) + length` when the remainder is below `0xfc`, otherwise `0xfc`
(`0x8fc02` through `0x8fc0f`). Bytes 1 and 3 have no store. After the
framer, `0x90040` calls slot `0x1a0` with the buffer and the allocated
size, then `ExFreePool`.

A second framer, at `0x8fa68`, copies to offset `0xc`. Its wrapper
`0x8fc60` then stores `2` at record byte `0x6`, a caller byte at `0x7`
and at `0x8`, `1` at `0xa`, and `0` at `0xb`. That wrapper is not slot
`0x100`. It is a different record. It is not the 32-bit layout.

`0x88d50` cuts the frame into `0x40`-byte pieces (`shrl $6` at
`0x88df2`, `movl $0x40, %edi` at `0x88dfb`, `andl $0x3f` at `0x88e02`).
A zero remainder is skipped. Each piece is handed to `0x95024`, which
writes the transfer descriptor: the word at offset 2 is `9` (`movl $9`
at `0x9507c`, `movw` at `0x95081`) and the word at offset 0 is `0x80`
(`movl $0x80` at `0x95086`, `movw` at `0x9508b`). On the `0x88d50` call,
`r9` is 0, so the flag dword at offset `0x20` is left 0. The pipe
handle at offset `0x18` is loaded from the comm object
(`movq 0x8(%rbp), %rax` then `movq 0x8(%rax), %rcx` at `0x9508f`). It
is a pointer, not an endpoint number. Function code `9` is
`URB_FUNCTION_BULK_OR_INTERRUPT_TRANSFER` in the Windows driver kit.
**Inferred** name. The 32-bit image stores size `0x48` for the same
function code. The 64-bit image stores size `0x80`. That is the
difference this listing shows.

### Endpoint

A search of the six `L6PODX3*.sys` images for a 7-byte USB endpoint
descriptor with bulk attributes found none. **Static, PE32+.** At
`0x94058` the driver calls `USBD_ParseConfigurationDescriptorEx`; its
return is retained as an interface descriptor. The helper separately walks
to descriptor type 5 and returns that pointer through an output argument.
The caller at `0x94282` passes the helper's return to `0x9409c`, while
saving the endpoint pointer separately. Consequently the copies at
`0x94120` and `0x9412a` read interface descriptor offsets 2 and 3, not
the separately returned endpoint descriptor. Their interface-number and
alternate-setting names follow the USB descriptor layout. The saved endpoint
pointer is passed to `0x944dc` at `0x942b9`; that helper constructs an
interface list and calls an imported configuration helper at `0x9463b`.
At `0x94366`–`0x94385` the code matches an interface entry against an
internal selector. At `0x94414`–`0x9444d` it compares another selector
with byte +`0x1a` of each 24-byte entry in that interface, and on a match
stores the entry pointer in an internal record at `0x944cc`. That layout
is consistent with the documented USBD pipe structure, but its names and
relationship to the send object are **inferred**. The binding of that
record to the comm object's pipe handle remains **unverified**. A compare at `0x94248` requires byte 9 of an internal
record to equal 1; its meaning is also **unverified**.

The URB pipe handle is loaded from comm+8. The x64 feature object associated
with the X3 PIDs has not been followed into dispatcher `+0x600`; macOS pipe
type and direction searches do not establish the Windows endpoint. The X3
endpoint number needs attributable configuration descriptor evidence and a
trace through pipe binding. An existing attributable complete configuration
descriptor or recorded enumeration needs model/PID and firmware provenance,
interface and alternate setting, and endpoint addresses and transfer types;
a recovered source-pinned descriptor would also help. That would establish
endpoint inventory, not which endpoint the send uses: separately trace or
correlate the selected entry through feature+`0x21e8`, dispatcher+`0x600`
and the URB handle. No device was opened to obtain evidence.

### Public Linux X3 and X3 Live connection evidence

The [#509 connection research](https://github.com/guirossibrum/VariaxWorkbench/issues/509#issuecomment-7494192671)
reports the pinned Linux kernel `13781efe819fdb9a5f5b786f7711214566dde6f0`
[`podhd.c`](https://github.com/torvalds/linux/blob/13781efe819fdb9a5f5b786f7711214566dde6f0/sound/usb/line6/podhd.c)
lines 99–142, 175–237 and 441–509,
[`driver.c`](https://github.com/torvalds/linux/blob/13781efe819fdb9a5f5b786f7711214566dde6f0/sound/usb/line6/driver.c)
lines 340–402, 468–471 and 783–788, and two public historical configuration
dumps. These are **source facts**
about that driver and the reported dumps, not a local device observation or
the Windows pipe binding above.

| Source | X3 bean `0e41:414a` | X3 Live `0e41:414b` | Pro `0e41:414c` |
| --- | --- | --- | --- |
| Linux driver | Binds interface 0; sets alt 1; claims control interface 1. | Same property choices. | No row in this kernel table. |
| [Public bean dump](https://svn.code.sf.net/p/line6linux/code/driver/branches/x3/x3_info/lsusb_x3) lines 29–97 / [Live dump](https://svn.code.sf.net/p/line6linux/code/driver/branches/x3/x3_info/lsusb_x3live) lines 28–96 | Interface 1 alt 0: bulk OUT `01`, IN `81`, 64-byte maximum; interface 0 alt 1: isochronous OUT `02` / IN `86`, 46 / 170 bytes. | Same reported configuration apart from product identity and string. | No dump identified. |
| Local Windows INF | Declares a bean binding. | Declares a Live binding. | Declares a Pro binding, with no endpoint map. |

The Linux properties select bulk control `01/81`, matching the reported
descriptors. They describe 48 kHz, S24_3LE, two playback and eight capture
channels; capture also starts a playback helper. They do not establish actual
audio behavior, endpoint admission in this app, or the Windows/macOS pipe
chosen for a GearBox send. The source-qualified Linux PCM description is
distinct from the existing PODxt Live route and does not authorize a stream.

The Linux driver's startup, **static in the pinned source**, waits 500 ms,
issues vendor `0x67` version requests, reads seventeen eight-byte locations
from `0xf000` through `0xf080`, enables remote wakeup, and reads the serial
location `0x80d0`. Its read helper polls with a bounded two-millisecond
interval. The driver comments that startup may not be needed for the bulk or
audio interfaces; neither that comment nor the static sequence proves a
device requirement. Requests that change configuration or enable a feature
are not passive observations. No startup request was sent here.

The [Line 6 schematic catalog](https://line6.com/technical-schematics/)
lists an X3/X3 Live drawing; the research reports its preliminary X3 Live
main-board sheet labels LPC2220, ADSP-21369 and CY7C68013A-56. This is
**static board evidence** for that drawing, not proof of what executes any
particular `.x3f` or of the bean or Pro board. No raw schematic or firmware
is committed. The public descriptor fields were independently reread from the
linked files without opening a device.

**Static, PE32+.** The `0x90040` wrapper calls the nonzeroing allocator,
then the framer without an intervening clear; the framer writes record
lengths, markers and payloads, but does not write header bytes 1 or 3. It
passes the allocated length to slot `0x1a0`. On the traced chunker path,
`0x88d50` divides that supplied length into `0x40` chunks and a remainder,
copies each piece to a transfer buffer, and builds its transfer descriptor.
This does not establish successful traffic or what a receiver requires.

**Synthetic model, not observed traffic.** Starting the frame with `0xa5`
and modeling the pinned framer stores preserves both unwritten header bytes
for lengths 12, 252, 253 and `0x80c`. At exactly 252 bytes, the short
branch writes a 256-byte record but the wrapper allocates and passes 260
bytes: four trailing bytes retain the sentinel in the model. On the traced
chunker path the supplied length yields four 64-byte pieces and a 4-byte
remainder descriptor, conditional on successful intermediate operations.
The model does not execute vendor code or prove those bytes reach a device;
other host paths and receiver treatment remain unverified.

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
`6`, the property constructor's `movb %al, 0xc(%esi)` and the counter
byte `01`, the Windows `movb $1` at record byte 2, the `0x40` chunk, the
URB words `9` and `0x48`, the macOS `movb $1` at slice offset `0x36533`,
the macOS constructor counter byte `01`, the macOS class immediates
`0x90000`, `0x4000e`, `0x40001`, `0x4000f`, `0x30004`, and `0x10007`,
and the 64-bit `movb $1`, offset-4 copy, class slot `0x100`, chunk
`0x40`, URB words `9` and
`0x80`, and descriptor type `5`. It also requires the dwords
`0x400a0004` and `0x20000300` in both GearBox images. It does not
execute those images.

`research/x3-host-messages.json` is the same operation list: addresses,
opcodes, lengths, waits, and failure codes. It has no tone payload.

## What remains unverified

- Bytes 1 and 3 of an MTF record. No builder stores them, and the
  64-bit allocator is `ExAllocatePool`. Receiver analysis or attributable
  independent traffic could establish their significance.
- Windows and macOS descriptor-to-pipe binding. The reported Linux X3 and
  Live endpoint inventory above does not establish either original driver's
  selected pipe, and the Pro descriptor remains unavailable. The endpoint
  descriptor is located separately from the interface fields copied by the
  64-bit driver; its address is not established by these images. Which
  feature object the dispatcher stores at
  `+0x600` for a Live unit was inferred from the PID compares, not
  followed as a store.
- Which reply opcode completes a tone send. The host wakes a waiter from
  reply `0x01`, `0x03`, and `0x22` only. Resume with an attributable reply
  trace or source-backed receiver/send helper, including its framing and
  length contract; stubbed sends do not establish actual replies.
- Names for session command ids 0, 1, 2, 3, 6, 7, and 8. The callers
  name the id by the immediate only.
- A USB message for a factory folder, a setup, a tuner, or VDI. Every
  direct call of `FUN_004a8f00` is one of the builders above, the
  constant buffer, or class `0x4000e`. The macOS send helper has the
  same three kinds of call. The other class reads, on both hosts, are
  `0x10007`, `0x4000f`, `0x40001`, and `0x30004`.
- Whether a session method later overwrites the constructor byte at
  session+`0x1c`. That absolute address occurs nowhere in GearBox.exe.
- The full receiver and persistence criteria. The bean and Live dispatcher
  fixtures substitute SRAM helpers and force a gate; Pro has no verified
  entry. Resume with the missing #502 receive/send and storage helper bodies
  or independently verified contracts, a source-qualified Pro entry, and
  attributable request/reply evidence. Stored-slot verification also needs
  the nonvolatile layout, commit and reset/boot semantics, and an independent
  write/reset/readback oracle. Synthetic retained RAM is not persistence.
