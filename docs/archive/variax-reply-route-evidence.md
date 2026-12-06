# Variax reply-route derivations

Moved here from the living page so that page can stay short. The findings
and the recommendation are in
[Variax reply size and stored-slot reads](../research/variax-reply-route.md)
([#540](https://github.com/guirossibrum/VariaxWorkbench/issues/540)).
Nothing here is a measured reply cap, and nothing here is sent to a device.

## Workbench 1.75 method list

**Static.** Re-read of the macOS and Windows 1.75 CFR decompilations of
`L6VariaxPatchManager` and of the shared `L6PatchManager`:

- `RequestDevicePatch` takes a program change only when the bank and slot
  are both given. It then always sends two `0x3C` requests (`EB_REQ_MSG`
  begins at byte 60), 32 words each, starting at word 851. It waits up to
  2,500 ms for a reply of `32 * 6 + 8` = 200 bytes whose opcode byte is 60.
  The method has no connection-mode test.
- `RequestDeviceEditBuffer` calls that method with bank and slot -1, so the
  current buffer is read with no program change.
- `RefreshBundle` and `RequestBundle` (the Backup task) both call
  `RequestDeviceBank`. Backup is the same per-preset sequence.
- DSP bypass is the get-block wrapper, and it does not read the mode.
- `OnCC` and `OnPC` return early only for mode 2 (Vetta). They do not change
  the read sequence for mode 0 or mode 1.
- Mode 0 is the direct guitar session (hardware id 21325): no `03 23`.
  Mode 1 enables `03 23` and sets the send chunk to 256. Both call
  `EnableVariaxMIDI` (`2A 01`).

A search of the macOS 1.75 CFR tree found no `new byte[]` template
beginning at 68.

## MIDI-rate floor

**Inferred**, if the guitar still shifts replies at 31,250 baud and 10 bits
per byte (3,125 bytes/s). This rate is not a measurement. The USB Interface
may packetize faster once the bytes have left the guitar. That faster rate
is unknown, so the table is a floor for the reply bytes alone.

| Transfer | Bytes | MIDI-rate time |
| --- | ---: | ---: |
| One 32-word `0x3C` framed reply | 200 | 64 ms |
| Two metadata replies, one preset | 400 | 128 ms |
| Sixty presets, metadata replies only | 24,000 | 7.7 s |
| One `0x45` framed reply | 6,561 | 2.10 s |
| Sixty `0x45` replies | 393,660 | 126 s |
| One preset, 35 chunk replies | 6,832 | 2.19 s |
| Sixty presets, chunk replies only | 409,920 | 131 s |

Request bytes and program changes add about a second to the metadata
column and about 15 s to the 2,100-request column (about 20 bytes per
`0x3C` request). The measured metadata wall on the PODxt route is the
16.8 s bypass window. The Rig Check catalogue's "About 4 minutes" for the
60-preset full-program sweep is the catalogue's duration, not a new timing
log.

Workbench HD's WinMM send waits `((length + 2) / 3) * 2` milliseconds
after `midiOutLongMsg`
([wire note](../reference/jtv-wire-transactions.md#winmm)). A 6,572-byte
one-shot send waits 4,382 ms. That budget is host send pacing.

## Shorter `0x21` payload, if a cap is later measured

**Inferred.** Use this only after a measured guitar-to-host framed-reply
cap sits below 963 bytes. The arithmetic is not a cap and not a workflow
default. Seven payload bytes pack to eight MIDI data bytes. A 147-byte
payload is 195 bytes on the wire (21 groups). The next group is 203. A
196-byte payload is 251 on the wire. A 3,276-byte program is then 23
windows or 17 windows. Against HD's four queries the extra cost is
framing: 19 extra requests per preset, about 10 s more reply bytes across
60 presets at the MIDI-rate floor. Payload packing stays 3,744 MIDI data
bytes when each window is a multiple of 7. The demonstrated 200-byte
replies and the failed 392-byte read do not create the cap this arithmetic
waits for.
