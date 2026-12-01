# POD HD500X offline identity

Issue [#32](https://github.com/guirossibrum/VariaxWorkbench/issues/32) records
what the local driver packages, public Line 6 catalog, public manuals, and
static Editor research establish for POD HD500X. The offline HD Edit file
library described below is not proof of device compatibility, a firmware image,
a record route, or permission to connect a device. Workbench HD and JTV-69 stay
on their own profiles. PODxt Live file id `0x0003000A` and USB product `0x4650`
stay on the initial rig.

`Session::pod_hd500x` returns this record only for `ProductProfile::PodHd500x`.
Workbench HD, JTV-69, and `Session::initial_rig` do not inherit it. Shared
open, edit, record-route, and firmware operations stay `Unverified`. Physical
operations stay `Locked`. No conversion or cross-flash function is provided.

## Driver packages

The hashes are the installer archives already in
[artifact provenance](artifact-provenance.md). This pass listed them with 7-Zip
and extracted text only. The Windows installer was not run. No `.sys`, DLL,
kext, or Mach-O was loaded.

| Archive | Artifact id | Bytes | SHA-256 |
| --- | --- | --- | --- |
| Line 6 Drivers Windows 4.2.7.7 | `driver-windows-4.2.7.7` | 29821648 | `dd2f3a787006ecb0341b0ff2f4a8699c00df274b494eb6ed2c6beae4e13c7b92` |
| Line 6 Audio-Midi Driver macOS 7.6.8 | `driver-macos-7.6.8` | 2869592 | `48099370936bea11e09b9d8ee4828e2c9050dd1a1da1586828b7f5a72b559436` |

7-Zip lists `Tools/Driver Archive/POD HD 500X/l6PODHD5SE.inf` inside the Windows
archive. A data extract of that member is 10484 bytes, MD5
`37f0d8c24dc286d2a629b8e6d7a2a261`, SHA-256
`50080c9e9efb7b104e2520ea577db3eb2c13f9c16fb0cf90c1628ef31f5b1790`.
The same directory lists `L6PODHD5SE.sys`, `L6PODHD5SE64.sys`,
`l6podhd5se.dll`, `l6podhd5se_x64.dll`, and `l6PODHD5SE.cat`. Those binaries
were not opened.

The macOS DMG lists `Line 6 Audio-Midi Driver.pkg` at 2786707 bytes, SHA-256
`34e32e3efc3f96330470576673c2252580d726f3d1e5e84c5fe5faaeb6ad0c4d`.
Inside that pkg, `Line_6_Audio_Driver.pkg/Payload` is 768396 bytes of gzip
whose uncompressed size is 2712064. That payload is a cpio archive. Both
`Line6AudioSigned.kext/Contents/Info.plist` and
`Line6AudioUnsigned.kext/Contents/Info.plist` in the cpio are 47343 bytes, MD5
`889903adc3cb5db09c17a9b4be9316b1`, SHA-256
`17f83de2fcfc818e7ea50699406fcbe7ab15ae52dd74db735a5f33e695c14b9a`.
The kext Mach-O files were listed and not loaded. No codesign check was made.
These member hashes are not the archive hashes.

## USB match

`l6PODHD5SE.inf` is dated `$Date: 2019/03/15 14:06:41 $`, `$Revision: 1.30 $`,
with `DriverVer=03/15/2019,4.2.7.7`. Both `Line6Mfg.NTx86` and
`Line6Mfg.NTamd64` match `USB\VID_0E41&PID_4159`. The strings name the device
"POD HD500X" and the ASIO entry "ASIO POD HD500X".

The Mac personalities `PODHD500X`, `PODHD500XBulk`, `PODHD500XDevice`, and
`PODHD500XClassic` use `idVendor` 3649 (`0x0E41`) and `idProduct` 16729
(`0x4159`). `PODHD500X` is interface 0, configuration 1, class
`com_line6_audio`. `PODHD500XBulk` is interface 1, configuration 1, class
`com_line6_driver_bulkpipecomm`. The device and classic personalities do not
state a configuration or interface number. This is a driver match table. It is
not a live enumeration and not a firmware product id.

The same Windows package has other INF hardware ids. They are not this
profile. POD HD500, without the X, is `USB\VID_0E41&PID_414D`. The Mac
`PODHD500` personalities use `idProduct` 16717, the same value. POD HD is
`0x4156`, POD HD Pro is `0x4157`, POD HD Pro X is `0x415A`, POD HD 300 is
`0x5057`, and POD HD 400 is `0x5058`. PODxt Live on the initial rig remains
`0x4650`.

### Offline Windows descriptor snapshot inspection

`rig::windows_descriptor` inspects only caller-owned returned bytes and
explicit offline completion status/count. Its source scope is Windows driver
4.2.7.7 and the extracted INF SHA-256
`50080c9e9efb7b104e2520ea577db3eb2c13f9c16fb0cf90c1628ef31f5b1790`.
The device descriptor path accepts success only when the supplied slice and
reported actual length agree and both are exactly 18 bytes, with `bLength=18`,
descriptor type 1, and nonzero `bNumConfigurations`. VID/PID are decoded
little-endian from offsets 8/10, and all raw bytes are retained. The
configuration snapshot path revalidates that caller-owned result and requires
the INF-qualified pair `0x0E41:0x4159`. It accepts caller-owned configuration
bytes plus explicit completion/actual-length facts and explicit configuration
index, configuration value, interface number, and alternate setting. Index is
bounded by validated `bNumConfigurations` and remains distinct from
`bConfigurationValue`; the source selection contract admits value 1. The
parser enforces the 0x400-byte source window, exact `wTotalLength` (trailing
bytes are rejected), descriptor bounds/progress, known descriptor minimum
lengths, distinct interface count, per-alternate endpoint counts, selected
interface/alternate presence, endpoint address/attribute reserved bits, and
duplicate endpoint addresses within the selected alternate. Unknown and
class-specific records and the complete bounded configuration are preserved.
Results expose immutable metadata only; no pipe handle or route plan is
constructed. Pending and negative completion return typed states without
examining response bytes; absent, inconsistent, short, malformed, ambiguous,
or contradictory results are rejected before field access.

The observed driver branch maps PID `0x4159` to two opaque record-list counts
of 2/2, irrespective of VID; other PIDs are explicitly unmapped. Rust's
conservative HD500X identity preflight separately requires the INF-qualified
pair `0x0E41:0x4159`. A match is still only an offline identity comparison:
hardware status stays `UnverifiedAndLocked`, endpoint knowledge stays
`Unknown`, `select_record_route` stays rejected, and audio open/capture stays
locked. Twelve synthetic module tests cover all device-descriptor truncation
lengths, configuration index/value separation, alternate selection, endpoint
decoding, opaque-byte preservation, configuration and nested-descriptor
boundaries, completion/length contradictions, profile gating, and route
non-promotion. Local `cargo test --offline --locked --all-features` passes 390
tests (305 library, 59 GUI, 26 integration); Clippy, formatting and diff-check
are verified for this implementation worktree. No request
builder, enumerator, device query, live configuration, pipe handle, or route
interpretation is implemented.

## Audio defaults

`L6PODHD5SE_NT_AddReg` and the amd64 copy set:

| Value | INF number |
| --- | --- |
| DefaultWordSize | 24 |
| DefaultSampleRate | 48000 |
| EngineFormatLock | 0 |
| ASIOPerfBufferSize | 512 |
| ASIOWordSize | 24 |

`EngineFormatLock` 0 means 48000 Hz and 24-bit are defaults. They are not a
negotiated format, not a PODxt Live Record Send route, and not an opened
stream. `SelectRecordRoute` on this profile stays `Unverified`. Capture,
playback, and driver bind stay `Locked`.

## Public catalog routes and private static materials

A GET of
`https://line6.com/software/index.html?hardware=POD%20HD500X&os=All`
returns the page shell. That response does not contain the release rows. The
page script loads rows only after `submit_form=set` and `submit_query=Show`.
The listing request is a GET of
`https://line6.com/software/index.html?hardware=POD%20HD500X&os=All&submit_form=set&submit_query=Show`.
On 2026-11-16 that request returned HTTP 200 and `text/html`, 315367 bytes,
SHA-256
`048b200988464d1e73942a36afe657e2af7e9aa933236b6000a452de48fe3657`.
An ignored local capture was used for the offline inspection. Its private
storage location and contents are not published. No account and no download
token were used.

That saved page lists POD HD500X Flash Memory v2.62 as release 6260. The
sidebar prints Version 2.62.00 and Released 4/9/15. The estimated size is
892 KB. The notes say to update USB Firmware (1.04) and Flash Memory (2.62).
Those are separate labels. No USB-firmware release id or image was obtained
through this public catalog.
The same page also lists Flash Memory v2.61 as release 6237, estimated
892 KB, and those notes also name USB Firmware (1.04). Release 6237 is not
the archived-container row. On 2026-11-16, without an account,
`https://line6.com/software/readeula.html?rid=6260` returned HTTP 302 to
`/account/login.html?user_attempt=download` and then HTTP 200 login HTML.
`https://line6.com/getrelease?rid=6260` returned HTTP 403. No image was saved
through that public route.

These results describe only the unauthenticated public routes checked on that
date. Owner-supplied private Editor, PHF, model/default, and firmware-image
materials have since been examined statically. Their files, extracted
contents, hashes, and private locations are intentionally not published here.
They supersede the earlier inference that no such artifacts were available;
they do not establish linkage to the public release ids, product applicability,
or an admitted application schema. No vendor process was executed.

Neither flash label is a FORM/L6FF product id or an installed-unit read.
`archived_firmware_product` stays empty. Version queries stay
`NotEstablished`.

The same saved page lists POD HD500X Edit release 9781 (macOS, sidebar
Version 2.27, Released 8/4/20, estimated 35 MB) and release 8559 (Windows,
sidebar Version 2.27, Released 9/10/18, estimated 37 MB). Each card's download
anchor is `readeula.html?rid=` plus that release id. The hidden input on each
card is `name="rid"`. Neither card publishes a CDN object name. A neighboring
Line 6 Monkey 1.78 card uses `/getrelease?rid=8688`. That request was not
repeated. The macOS Edit notes mention an installer customization screen.
That text is not a driver procedure and was not followed. Older rows on the
same page, including Edit 2.26, are not registered here. One older description
calls Edit an editor/librarian and says one build adds HD Model Pack support.
That text does not include a preset container or a model id.

## Public Edit 2.27 routes and private static materials

On 2026-11-16, HEAD requests without an account and without following the
redirect returned:

| Release | URL | Result | Date |
| --- | --- | --- | --- |
| 9781 | `https://line6.com/software/readeula.html?rid=9781` | HTTP 302 to `/account/login.html?user_attempt=download` | Mon, 16 Nov 2026 04:19:45 GMT |
| 8559 | `https://line6.com/software/readeula.html?rid=8559` | HTTP 302 to `/account/login.html?user_attempt=download` | Mon, 16 Nov 2026 04:19:46 GMT |
| 9781 directory | `https://l6c-acdn2.line6.net/media/software/9781/` | HTTP 404, content-length 213 | Mon, 16 Nov 2026 04:19:47 GMT |
| 8559 directory | `https://l6c-acdn2.line6.net/media/software/8559/` | HTTP 404, content-length 213 | Mon, 16 Nov 2026 04:19:48 GMT |

The login page was not requested. No cookie was stored. Flash release 6260
was not requested again. The known public CDN object in this crate is Central
1.00 at `media/software/12401/Line6CentralInstaller1.00.exe`. The Edit cards
do not name a file, so no Edit object name was guessed. A 404 from those
directory HEAD requests can coexist with a public named object.

Wayback CDX returned HTTP 200 and a 3-byte empty JSON array for
`line6.com/software/readeula.html?rid=9781` and for
`line6.com/data/*HD500X*Edit*`. The second pattern does not describe the
manual URLs below, which were fetched directly.

A plaintext search of the locally recorded `monkey-windows-1.77`, both archive names of
`monkey-macos-1.78`, and `central-windows-1.00` found none of `HD500X`,
`9781`, `8559`, `POD HD500X Edit`, `l6c-acdn`, `media/software`, `.5xe`, or
`.h5e`. Those scanned archives were not run. Separate owner-supplied Editor
materials have since been examined statically; no vendor process was run, and
tests do not reopen either private or scanned source artifacts.

## Public manuals name files and do not define them

Two PDFs were captured locally for offline inspection and were not executed.
Their private storage location is not published.

| Manual | Bytes | PDF | SHA-256 |
| --- | --- | --- | --- |
| Edit Pilot's Guide Rev B | 3017205 | 1.7 | `853bdf6b5bf361b56a17e938e0b7d4f4e6140ecbb093b574977380b0c4e19cac` |
| Edit Installer Guide Rev A | 4294046 | 1.6 | `7eef1aefbe5d16f30f04fabbc3c9cdc149854397b1f3a317bd2ea7ff855e5435` |

Pilot's Guide Rev B:
`https://line6.com/data/6/0a06434cb25651dddc9192349/application/pdf/POD%20HD500X%20Edit%20Pilot%27s%20Guide%20-%20English%20%28%20Rev%20B%20%29.pdf`.
Its coverage line says it covers POD HD500X Edit version 1.0 and Flash Memory
version 1.0 or later. It prints a computer preset as POD HD500X Edit Preset
(`.5xe`), a Bundle of the set lists as (`.5xb`), and a Set List file as
(`.5xs`).

Installer Guide Rev A:
`https://line6.com/data/6/0a06434c122752169db7bc869/application/pdf/POD%20HD500X%20Edit%20Installer%20Guide%20-%20English%20%28%20Rev%20A%20%29.pdf`.
The file is copyright 2013 and does not print an Edit 2.27 label. It says a
download from the software page is a `.dmg` opened to `POD HD500X Edit.mpkg`.
Its Windows association sentence prints `.h5e` Preset, `.h3b` Bundle, and
`.h5s` Set List. Those suffixes are not the Pilot's Guide suffixes. This
record keeps both printed sets and does not choose one. Neither guide gives a
byte layout, a file product id, a model id, or an effect id. The `.dmg` and
`POD HD500X Edit.mpkg` names describe the guide only; the public catalog route
did not supply those named payloads. Private Editor materials are separate,
owner-supplied evidence.

The device Advanced Guide Rev A at
`https://line6.com/data/6/0a06434c6fb051e03e8ab63dc/application/pdf/POD%20HD500X%20Advanced%20Guide%20-%20English%20(%20Rev%20A%20).pdf`
was not downloaded during the earlier pass. A later bounded acquisition and
page-cited capability/routing study is now recorded in the
[Advanced Guide evidence](pod-hd500x-advanced-guide.md). It adds documented
behavior, not preset/model identities or a codec.

The v2.62 notes name three optional amp/cab packs and eight setlist display
names, including VARIAX. They also say selecting a preset from that setlist
may recall a guitar model on a connected Variax. Those sentences are release
notes. They are not a file format, not model or effect ids, and not JTV or
Workbench HD compatibility. This crate does not store the names as a bank and
does not recall or convert presets.

Static Editor 2.27 resource metadata associates H5EP presets, H5ES setlists and
H5EB bundles with the HD500X Edit file group. The offline library parses their
fixed nested framing, preserves unknown header/context and trailing bytes,
extracts child records as separate items, and saves new copies without
overwriting. H5EP parsing also validates a bounded subset of model classes and
tail flags. Its reversible word conversion is limited to statically traced
fields. The library edits source-identified primary type-1 and selected numeric
rows using recovered model/key mappings. The corrected full descriptor matrix
has 364 populated primary type-1 model/key rows across 108 models; all are
exposed through the common type-1 path. The earlier 184-row mapping covered a
subset and is superseded. The library also exposes 80 non-type-1 numeric rows.
Type-1 values use the editor's shared integer 0..100, step-1 setup and
normalized float path. These are editor values, not physical units or device
defaults. Auxiliary widgets and the separate EDI widget path remain opaque;
non-value bytes are preserved. General model defaults and replacement
semantics remain unavailable except for the separately typed Octave Fuzz
replacements, the Noise Gate operation, the eight-target dynamics/FX and reverb
batches, and the finite twelve-target distortion/fuzz batch
documented below. None of these editor values establish physical device
availability.

### Bounded Octave Fuzz to Vintage Pre defaults

The standalone file library and GUI expose one explicit model replacement:
an existing valid Octave Fuzz model (`0x0205000C`) in any of the eight FX slots
can be replaced with Vintage Pre (`0x020C000E`) and its source-derived defaults.
The API accepts a typed FX slot, not an arbitrary model id or a vendor session
context. H5ES/H5EB children are extracted as independent H5EP library items;
the parent container remains unchanged.

Before mutation, the operation requires validity byte 1, enable byte 0 or 1,
row count 5 through 12, the five known default keys exactly once in the first
five rows (any order), and all twelve assignment-marker bytes in 0/1/2. It
rejects malformed input without changing file bytes or library dirty state.
On success it writes the model DWORD, five ordered key/value pairs
(`3F100002`, `3F100003`, `3F100004`, `3F100005`, `3F100001`, each with zero
value), count 5, and clears only the first byte of each of the twelve marker
DWORDs. Enable, reserved fields, the remaining bytes of marker DWORDs, rows
5–11 (including later duplicates), H5EP framing, trailing bytes and all other
slots remain unchanged. Changed DWORDs use the existing H5EP big-endian file
mapping. This is a conservative supported-input policy derived from the
source-backed standalone operation; it does not claim universal vendor
acceptance or physical applicability. The operation is an explicit user
action and does not run on selection or rendering. Save-copy remains
non-overwriting; library revert and the GUI quit guard retain the existing
dirty-state flow. Focused checks passed on implementation head
`9bb4d617dcac0f4c50209ae06b53913a302b4929`.

### Bounded Octave Fuzz to Screamer defaults

The same shared file library/session and explicit GUI expose a second,
independently typed operation: an existing valid Octave Fuzz (`0x0205000C`)
in any FX slot can be replaced with Screamer (`0x0205000E`) and its source
defaults. The retained Editor 2.27 static initializer confirms descriptor row
1 at `0x00520124`; its first five defaults are keys `0x3F100001` through
`0x3F100005` in ascending order, each selector 1 with zero value bits. Rows
5–10 have zero keys and are skipped by the builder. This is descriptor and
initializer evidence, not vendor execution or callback parity.

Admission is limited to a standalone H5EP or an independently extracted H5ES/
H5EB child and a typed slot 0–7. The conservative checks require the exact
old model, validity 1, enable 0/1, count 5–12, each of the five keys once in
the first five rows in any order, and all twelve marker bytes in 0/1/2.
Rejection is atomic. Success writes model `0x0205000E`, the ordered five
key/zero-value rows and count 5; it clears only the first marker byte in each
of twelve rows. Validity and enable/reserved bytes remain unchanged, as do
rows 5–11 (including later duplicates), all unrelated slots, file framing,
trailing bytes and an H5ES/H5EB parent. The candidate is reparsed before
commit. This is not a generic model/default setter and does not run on
selection or rendering. Both explicit replacements share rejection coverage
for invalid validity, enable, count, key prefix, duplicate prefix, old model,
and marker inputs, checking bytes plus library baseline/dirty/revert state.
The GUI lifecycle exercises each replacement through cancel, failing and
colliding save destinations, successful save/reopen, and quit protection.
Extracted H5ES and H5EB child tests check parent preservation; the H5EB case
also checks dirty/revert state.

### Bounded Octave Fuzz to Noise Gate defaults

The standalone H5EP library, shared Session, and explicit GUI action also
admit one separate Noise Gate transition (`0x02000011`) with two ordered
default keys, `0x3F100001` and `0x3F100002`, both written with zero values.
The static source is the POD HD500X Edit 2.27 PE32 i386 image, SHA-256
`871c86da6b6810307dc201297d8411f2b2f7eec7e4c3e150f0aa881f8c89afe2`; its
retained model/default record identifies the Noise Gate row and these two
ordered keys with selected zero DWORDs. This is source evidence for the
offline default bytes only, not an execution or compatibility result.
This target remains a dedicated typed operation and does not expand the
closed twelve-target distortion/fuzz enum. It accepts only an existing
Octave Fuzz (`0x0205000C`) in an explicit slot 0–7, a standalone H5EP v1
record (or separately extracted child), validity byte 1, enable byte 0/1,
count 5–12, the five source keys exactly once in the first five rows in any
order, and all twelve marker bytes in 0/1/2. It stages and reparses before
publication. Success writes the model word, the two ordered key/zero-value
rows, count 2, and zeroes only the first marker byte of each of twelve rows.
Enable, validity, reserved bytes, marker bytes 1–3, rows 2–11 (including later
duplicates), unrelated slots, framing, suffixes and any container parent stay
byte-identical. This bounded static-derived write does not claim physical
applicability or original-editor callback parity. The retained configured-run
logs for the earlier head `0136fe4ead0d0450b0716df9061034767e56a049` report
355 tests per check (270 library, 59 GUI, 26 integration). The earlier local
357-test / 28-integration claim has no retained log and is withdrawn. The new
eight-target implementation's focused checks are submitted through the
coordinator for its exact implementation head; no result is claimed here.

### Bounded Octave Fuzz to eight source-derived FX defaults

The standalone H5EP library, shared Session, and explicit GUI expose a closed
eight-target transition from a valid Octave Fuzz model (`0x0205000C`): Hard
Gate (`0x02000013`), Boost Comp (`0x02000012`), Red Comp (`0x0200000B`), Blue
Comp (`0x0200000C`), Blue Comp Treb (`0x0200000D`), Vetta Comp (`0x0200000F`),
Vetta Juice (`0x02000010`), and Tube Comp (`0x0200000E`). Defaults retain the
source visitation order and raw zero value words: Hard Gate has four keys
`0x3F100000` through `0x3F100003`; Boost Comp has five keys `0x3F100001` through
`0x3F100005`; Red Comp, Blue Comp, Vetta Comp, Vetta Juice and Tube Comp have
`0x3F100001, 0x3F100002`; Blue Comp Treb has the reversed order
`0x3F100002, 0x3F100001`. The Hard Gate `0x3F100000` key is retained as an
ordinary source key without assigning it a semantic label or unit.

The API accepts an existing typed FX slot 0–7 and only one member of this
closed target enum. It reuses the existing exact OCFZ guards: current model,
validity 1, enable 0/1, count 5–12, the five known OCFZ keys exactly once in
the first five rows in any order, and all twelve first marker bytes in 0/1/2.
Later duplicate keys remain allowed; no all-twelve-key uniqueness guard or
generic model setter is added. H5ES/H5EB children are separate H5EP library
items and container parents remain unchanged.

Success stages and reparses the complete file after writing the big-endian
target model, ordered key/zero-value prefix and count, and clearing only the
first marker byte of each of twelve rows. Enable, validity, reserved bytes,
non-emitted row data, marker tail bytes, unrelated slots, framing and suffixes
are preserved. Synthetic expected-envelope checks cover all eight targets,
all eight slots, enable/count boundaries, all 120 accepted first-five key
orders, later duplicates, marker coverage, and guard rejection. The rendered
GUI path exercises explicit Apply, dirty/revert, save cancellation/failures,
destination collision, successful copy/reopen and quit protection. These
checks passed all four configured focused checks on exact implementation head
`da3e9763afbf47c706b6d69997830875c44a4b33`; each functional selection
reported 358 tests (273 library, 59 GUI, 26 integration), and GitHub Actions
run [44685712396](https://github.com/guirossibrum/VariaxWorkbench/actions/runs/44685712396)
passed. These historical results apply to that dynamics/FX head. The later
exact head `979aba7bc04f4e135b9bc8e95e25ef4c43daee68` passed all four
configured focused checks in run `4a575fd1-4511-46a0-8bc7-9decdec0694d`;
each functional selection reports 360 tests (275 library, 59 GUI, 26
integration). That run covers the reverb batch as well as the retained
implementation. No physical applicability or callback-context parity is
claimed.

### Bounded Octave Fuzz to eight source-derived reverb defaults

The separate closed `HdReverbDefault` batch admits Octo (`0x02040023`),
Ducking (`0x02040022`), Plate (`0x0204001E`), Room (`0x0204001F`), Chamber
(`0x02040020`), Hall (`0x02040021`), Cave (`0x02040024`), and Tile
(`0x02040025`). The retained Edit 2.27 registry/default/runtime-init sources
join consecutive rows 24–31 to these model IDs and four emitted parameter keys
in the listed order: `0x3F100001`, `0x3F100002`, `0x3F100003`, and
`0x3F100005`. The active selectors are `0x01` and choose raw A bits
`0x00000000`; the alternate B bits are also zero. Remaining zero-key candidates
are skipped. These are static raw defaults only, not units or sound claims.

The operation has its own closed enum and explicit GUI action, while reusing
the strict standalone H5EP OCFZ guards and candidate/reparse boundary above.
It changes only the model word, four ordered key/zero-value rows, count 4, and
the first marker byte for each of twelve rows. Other rows and bytes, enable,
validity, marker tails, unrelated slots, framing, suffixes and extracted
H5ES/H5EB parents remain preserved. Independent 4,151-byte synthetic vectors
cover all eight outputs; additional checks cover all slots, both enable states,
count boundaries, all 120 accepted source-key orders, marker values and
atomic guard rejection. The shared-session and rendered GUI tests cover
extracted-child isolation and the explicit Apply/save/reopen/dirty/quit path.
On implementation head `4081049d8fbbf75b226afe75c2f620f7f89d9ddd`, focused run
`0c0a44d2-fe52-421a-b774-5cbd21dce0c8` passed `functional:cargo-gui-usb`
(360 tests: 275 library, 59 GUI, 26 integration) and
`lint:cargo-clippy` (`-D warnings`). Evidence is static and synthetic; no
vendor runtime, physical applicability or callback-context parity is claimed.
All four configured focused checks also passed on later exact head
`979aba7bc04f4e135b9bc8e95e25ef4c43daee68` in run
`4a575fd1-4511-46a0-8bc7-9decdec0694d` (360 tests per functional selection:
275 library, 59 GUI, 26 integration). This result does not establish physical
compatibility.

### Bounded Octave Fuzz to Sub Octave Fuzz defaults

The fourth separately typed operation replaces an existing Octave Fuzz
(`0x0205000C`) in public FX slot 0–7 with Sub Octave Fuzz
(`0x02050014`, SFUZ). The retained POD HD500X Edit 2.27 PE32 i386 image
(SHA-256 `871c86da6b6810307dc201297d8411f2b2f7eec7e4c3e150f0aa881f8c89afe2`)
identifies SFUZ as descriptor row 13 at `0x00522674`. Its initialized prefix
is keys `0x3F100001` through `0x3F100005` in ascending order, each selector 1
with selected zero DWORD bits. Six remaining zero-key candidates are skipped
by the admitted standalone builder. This is static initializer evidence, not
vendor execution or callback parity.

The operation uses the same H5EP-only guards and atomic candidate/reparse
policy as the two prior transitions. Source runtime slots 4–11 correspond to
public/file slots 0–7; the body block is `0x428 + 0x100 * slot`, excluding the
0x28-byte H5EP header. It writes model `0x02050014`, the ordered five
key/zero-value rows, count 5, and clears only the first byte of each of twelve
marker DWORDs. It preserves enable, validity, reserved bytes, marker bytes
1–3, rows 5–11 (including later duplicates), unrelated slots, framing,
trailing bytes and any H5ES/H5EB parent. Malformed inputs and direct container
edits are rejected without mutation; extract a child before editing. The GUI
exposes a separate explicit action and does not mutate on selection or
rendering. Physical compatibility remains unknown.

### Admitted batch of twelve Octave Fuzz defaults

The closed `HdDistortionDefault` choice and one explicit batch Apply action
cover exactly these targets. The retained POD HD500X Edit 2.27 PE32 image has
SHA-256
`871c86da6b6810307dc201297d8411f2b2f7eec7e4c3e150f0aa881f8c89afe2`; the
descriptor rows below were joined to their retained eleven-candidate default
records and five key/value initializer stores. The joined default matrix hash
is `11730db4a0e04fa176422a1e6518d5afcc49735dbef510918b2612b330455877`.
Those hashes identify private evidence and do not include vendor material in
this repository.

| Target | Model ID | Descriptor row / address |
| --- | --- | --- |
| Jet Fuzz | `0x0205000A` | 2 / `0x00520440` |
| Buzz Saw | `0x02050015` | 3 / `0x0052075C` |
| Classic Distortion | `0x0205000B` | 4 / `0x00520A78` |
| Color Drive | `0x02050018` | 5 / `0x00520D94` |
| Facial Fuzz | `0x02050011` | 6 / `0x005210B0` |
| Fuzz Pi | `0x0205000F` | 7 / `0x005213CC` |
| Heavy Distortion | `0x02050016` | 8 / `0x005216E8` |
| Jumbo Fuzz | `0x02050017` | 9 / `0x00521A04` |
| Line 6 Distortion | `0x02050012` | 10 / `0x00521D20` |
| Line 6 Drive | `0x02050013` | 11 / `0x0052203C` |
| Overdrive | `0x02050010` | 12 / `0x00522358` |
| Tube Drive | `0x0205000D` | 14 / `0x00522990` |

Each retained initializer record has eleven candidates. The first five active
rows use keys `0x3F100001` through `0x3F100005` in ascending order, selector 1,
and selected zero DWORD values; six remaining candidates have zero keys and
are skipped. This is a finite source-backed editor-default operation, not a
general model catalog or physical capability claim. It replaces values with
the target defaults; it does not migrate the Octave Fuzz's values or labels.

The operation reuses the standalone H5EP contract above: slot 0–7, exact old
model `0x0205000C`, validity 1, enable 0/1, count 5–12, the five known source
keys exactly once in the first five rows in any order, and twelve first-byte
assignment markers in 0/1/2. It rejects out-of-set targets by construction and
rejects failed guards before mutation. The candidate write changes only the
target model DWORD, five ascending key/zero-value rows, count 5, and the first
byte of each of twelve markers. It preserves all other bytes, later duplicate
rows, marker tails, the remaining rows, enable/reserved fields, other FX slots,
H5EP framing/context/trailer and extracted H5ES/H5EB parents. Candidate bytes
are reparsed before commit. The batch has been implemented on the current PR
branch; all four configured focused checks pass on exact head
`979aba7bc04f4e135b9bc8e95e25ef4c43daee68` in coordinator run
`4a575fd1-4511-46a0-8bc7-9decdec0694d` (360 tests per functional selection:
275 library, 59 GUI, 26 integration). GUI target selection and rendering do
not apply it. No vendor execution, product applicability or callback parity is
established.

### Bounded FX enable/disable flag

The shared library admits enable/disable only for an existing valid H5EP FX
block whose model id appears in the current source-joined typed control tables.
That limited set is not a complete model catalog and does not add model
selection. The POD HD500X session is required for this write; H5EP parsing
requires file version 1, while unknown internal header words remain opaque and
physical target applicability remains unknown.

The source-traced byte is `B+8`, where public FX slot 0–7 maps to body block
`B = 0x428 + 0x100 * slot`. A nonzero byte reads as enabled, but a write
requires the existing byte to be canonical `0` or `1`; both requested values
reject a noncanonical byte without changing it. A canonical no-op preserves
the whole file, while a real state change writes only the requested `0` or `1`
at `H5EP_HEADER_BYTES + B + 8`. The operation rejects the empty
`0x02000000` block, unknown models, invalid slot validity and unsupported
H5EP versions before mutation. Candidate bytes are reparsed before publishing.
Extracted H5ES/H5EB children are independent library entries, so their parents
stay byte-identical. The GUI exposes a single offline action only for an
admitted current selection; save remains a non-overwriting copy operation and
unsaved changes stay protected by the existing quit prompt.

Seven new synthetic tests cover both requested states across all eight slots,
canonical no-ops, both requests against noncanonical bytes, unknown/empty/invalid
blocks, version rejection, dirty/revert state, H5ES/H5EB parent preservation,
target profile checks, and GUI save collision/failure/reopen/quit behavior.
These tests do not validate a physical product or original-editor event parity.

### Bounded type-9 three-choice controls

The offline H5EP library exposes four exact revision-3 Editor 2.27 type-9
model/key associations: `0x020A0014/0x3F100004`,
`0x020A0010/0x3F100004`, `0x020A000F/0x3F100004`, and
`0x020A0012/0x3F100003`. Three additional tuples were admitted from the
initialized descriptor stores in the private revision-3 static analysis; this
bounded list is not an exhaustive descriptor catalog. All four use neutral UI
labels `Choice 0`, `Choice 1`, and `Choice 2`, with exact serialized big-endian
f32 words `00000000`, `3F000000`, and `3F800000`. The typed file slot is
`HdFxSlot(0..=7)` and maps to body block `0x428 + slot*0x100`; descriptor
ordinals and vendor runtime selectors are not converted into file slots. These
source/applicability observations do not prove physical HD500X compatibility.

The setter first relies on the full H5EP v1 parser, then requires the exact
exact model/key association, validity byte `B+0x0b == 1`, canonical enable byte `B+8` in 0/1, row
count `B+0x0f` in 1..=12, exactly one matching key among all twelve rows (even
outside the count), target row below the declared count, and zero assignment
marker at row `+0x10`. The count rule is a conservative application guard;
the legacy parser does not itself validate that byte. Disabled-but-valid
effects remain editable and the enable byte is preserved. The operation rejects
non-finite current values, while getters retain their raw bits as a distinct
non-finite state; unknown finite values remain lossless on load and can be
replaced only by an explicit choice. Same-word no-ops occur only after every
guard succeeds. A candidate changes only the unique value DWORD, is reparsed as
a complete H5EP record, then becomes the in-memory edit. H5ES/H5EB children
must be independently extracted; the enclosing parents are never mutated.

The GUI stages a choice per selected library entry and file FX slot across
frames. Apply and Discard are explicit; changing file/slot/model, loading or
reverting clears stale staged state. Staged choices participate in the quit
guard and are never applied implicitly. The shared Session write requires the
POD HD500X extension profile; other profiles and non-H5EP entries reject.
Synthetic tests exercise all eight slots, rows 0/5/11, all choices, both enable
states, unknown finite/no-op/non-finite values, malformed/count/model/validity/
marker/missing/duplicate rejection, full-file preservation, session/library
gates, GUI callback staging across frames, save/reopen, and staged/ordinary
quit decisions. The exact-head configured check result is recorded on PR #109;
older check totals do not cover this operation. None of these tests establish
physical compatibility or audio behavior.

### Bounded type-8 two-choice control

The offline library exposes one exact type-8 association admitted from the
revision-3 Editor 2.27 descriptor initialization: model `0x020A0013`, key
`0x3F100004`. Its choices use neutral labels `Choice 0` and `Choice 1`, with
big-endian f32 words `00000000` and `3F800000`. This is a separately typed
two-choice API; type-9 Choice 2 cannot be supplied. The descriptor does not
establish user-facing names, units, default semantics, or physical
compatibility.

The writer uses the same strict H5EP v1 framing, explicit file slot 0–7,
validity/enable/count/unique-key/row-within-count/zero-marker guards as the
type-9 writer. It preserves finite unknown imports until explicit replacement,
retains non-finite raw words for reading while rejecting edits to them, runs
guards before same-word no-ops, stages a complete candidate, reparses it, and
changes only the four value bytes. H5ES/H5EB entries remain separate; a child
must be extracted before editing. The shared POD HD500X extension Session is
required. GUI Apply/Discard is explicit and stages by entry/slot/model; a file,
slot, or model-context change invalidates the stage. Tests cover the eight file
slots, representative first/middle/last rows and both enable states, literal
serialized words, checked-in full-file source and both expected vectors with
suffix/opaque-byte comparison and no-op, unknown/non-finite reads, malformed
and cross-type rejection, profile/library gates, extracted-child isolation,
save collision/reopen/revert, and GUI apply/discard/context switching,
including same-file/same-slot type-9↔type-8 invalidation and invalid-marker
Apply rejection with pending/dirty/baseline preservation. Non-finite and
unavailable GUI inputs cannot be staged. These are offline synthetic checks,
not physical-device evidence. The conditional editor/context path
`0x00413EB0`/`0x00414E30` remains unresolved: its context checks and update
notifications are not implemented here. This conservative file edit does not
claim complete callback, UI, or runtime parity.

### Additional selected numeric control contracts

The retained Editor 2.27 callback matrix has 80 active non-type-1 numeric rows
across 17 widget tags. The offline library now admits 80 source-joined rows
across 17 tags and 65 descriptor model IDs. It exposes a known control label
where an earlier static join established one; otherwise the UI uses the raw
parameter key so it does not invent a name. Model IDs and labels are editor
internal descriptor values, not physical-product capability claims.

The exact integer arguments passed to the source widget setup are listed by
raw tag below. Each admitted row also maps through configured float endpoints
0.0 and 1.0. The Rust editor requires exact round-tripping through that integer
grid, a matching model and key, and a zero row flag; edits change only the first
matching four-byte float value. These bounds and labels do not establish
physical units, audible ranges, device defaults, or availability on a connected
POD. Auxiliary widget data remains opaque.

The retained Edit 2.27 disassembly provides the conversion order for the
admitted rows: integer `value - min` and `max - min` are formed in 32-bit
registers, the numerator is loaded to x87, divided by the integer width, mapped
through the configured 0.0..1.0 endpoints, then stored as a DWORD float. Tag
`0x10` follows a separate converter with the same observed endpoints. The
independent fixed-word regression fixtures record interior inputs and edited
outputs for all 16 admitted tags, including negative and nonzero minima; these
test raw-word decoding, direct/shared edits, unrelated-byte preservation and
saved-file reparse. This is a source-derived offline contract, not a claim of
audio equivalence, physical behavior or full editor parity.

| Raw widget tag | Active rows | Editor integer bounds |
| --- | ---: | --- |
| `0x05` | 9 | 0..240 |
| `0x06` | 2 | 0..220 |
| `0x07` | 1 | 0..360 |
| `0x08` | 2 | -96..0 |
| `0x09` | 1 | -80..0 |
| `0x0A` | 1 | 0..24 |
| `0x0D` | 25 | 0..1400 |
| `0x0E` | 1 | 0..1400 |
| `0x0F` | 1 | 0..3520 |
| `0x10` | 20 | 20..2000 |
| `0x11` | 11 | 0..200 |
| `0x12` | 1 | 0..800 |
| `0x13` | 1 | 0..4000 |
| `0x14` | 1 | -240..240 |
| `0x16` | 1 | 0..200 |
| `0x1A` | 1 | 20..500 |

### Selected primary type-1 effect controls

The corrected source matrix contains 364 active type-1 primary rows across 108
model IDs. The GUI/session exposes each source-joined model/key/resource-label
row. This reconciles the previous 184-row mapped subset with the 180 additional
rows in the corrected full matrix. The primary knob setup uses source integer
arguments 0..100 with step 1 and a normalized float mapping; these are editor
values, not physical percentages or device defaults. The separate auxiliary
EDI widget path is not included. Each edit requires a matching model/key, zero
assignment flag and an exact percent-grid value, and changes only the first
matching float value word.

The active tag `0x1B` row on Vintage Pre is admitted only for its primary
widget: model `0x020C000E`, key `0x3F100005`, integer editor range 0..15,000,
normalized float 0..1. The constructor, getter/converter and virtual setter
trace show that this primary knob clamps to its configured range and stores
the converted normalized float in the first matching existing keyed row. Its
separate EDI edit-widget setup uses 0..150,000 and is not used for this row;
the row's auxiliary coordinates are sentinels. The post-write root `+0x40`
receiver and virtual `+0x28` callback remain unidentified, so this operation
does not claim full event aftermath or original-editor equivalence. Its UI
label remains the key; no physical unit, domain, or model-specific default is
inferred.

Together with the 80 selected non-type-1 numeric controls, the library exposes
444 source-identified controls across 143 descriptor model IDs (364 primary
type-1 rows across 108 IDs and 80 numeric rows across 65 IDs, covering 17
widget tags). No active primary type-1 model/key row in the corrected matrix
remains unexposed. This remains a bounded subset: auxiliary widgets, option
controls and other type families remain unimplemented. General model defaults
and replacements remain unavailable beyond the four bounded Octave Fuzz
operations and the exact twelve-target batch above. All four configured
focused checks pass on implementation head
`979aba7bc04f4e135b9bc8e95e25ef4c43daee68` in run
`4a575fd1-4511-46a0-8bc7-9decdec0694d` (360 tests per functional selection:
275 library, 59 GUI, 26 integration). Original-editor parity is not established.
Unknown, assigned, or
off-grid values stay unchanged.

### Source erratum: Screamer and Tube Drive

An earlier private Editor 2.27 join misattributed model ID `0x0205000D` to
Screamer. The corrected Windows Edit 2.27 static descriptor/registry join is:
descriptor row 1 at `0x00520124`, model `0x0205000E`, Screamer with TONE; and
descriptor row 14 at `0x00522990`, model `0x0205000D`, Tube Drive with MID.
Octave Fuzz is descriptor row 0 at `0x0051FE08`, model `0x0205000C`, with MID.
The controls share the five primary type-1 key positions, but labels and model
gates are model-specific. This erratum supersedes the earlier model name
assignment; it does not change the common type-1 primary numeric callback,
first keyed-row lookup, float32 value write, dirty-state behavior, normalized
grid restriction adopted by this Rust subset, or four-byte-only edit. It does
not admit auxiliary widgets, general effect defaults, a complete effect
catalog, or physical product applicability. The three separately typed bounded
Octave Fuzz replacements use source-confirmed ordered-prefix defaults and
conservative file guards; they are not a general extension of this value edit.
Earlier private reports
remain preserved as historical evidence; the private correction note records
which model-name conclusions they got wrong.

This Edit file association does not prove device target compatibility. In
particular, H5EP byte `0x0b` belongs to a context dword supplied by the writer;
the H5EP reader checks the magic/version but does not compare that byte as a
product id. Third-party source comments assigning `0x2d` or `0x2e` to device
families therefore do not establish target identity. Product attribution,
physical compatibility, broad model/effect semantics, other control ranges,
and original-editor parity remain unresolved. The GUI exposes this path as a
separate offline HD Edit library, while the shared session's product capability
remains `Unverified`. PODxt Live tones and original Variax files are not
rewritten into another format. Synthetic fixtures validate only the
implemented subset and do not reopen independent captures or private source
materials.

### Writer context and the limits of byte `0x0b`

The Editor 2.27 static source trace follows `FUN_0040dd80` through
`FUN_00410730` to `FUN_004108f0`. `FUN_0040dd80` bounds the setlist and preset
indices, selects the patch pointer from the table at state offset `0x44`, and
passes that patch into the copy/write path. The raw writer reads header word 2
from the nested context object's `+0x2c` field and word 3 from `+0x1950`,
placing them at file offsets `0x08` and `0x0c`. It emits ten big-endian 32-bit
words: words 0–1 are magic/version, words 2–5 (`0x08`–`0x17`) come from
context, and words 6–9 (`0x18`–`0x27`) are zeroed. Thus byte `0x0b` is the
fourth byte of the copied `+0x2c` field. The upstream store/constructor that
assigns this field, and any relationship to a product/profile selector, remain
untraced. Reader `FUN_00410a50` converts the body back and checks only
magic/version; it does not compare or retain header words 2–9 as identity.

The field read is established; its semantic producer is not. A separate
Central static product key (`0x00140005`) has no
proven join to this H5EP field or reader. Consequently, neither the writer
trace nor the file-group association establishes a POD HD500X target ID. The
often repeated third-party `0x2d`/`0x2e` labels remain unregistered claims.
These narrow edit-domain conclusions are based on private static reports
identified by SHA-256 `04be402d5444356e0d31ab0bbb26e09b4bb75fcb0723d285f67b3be783d828c1`,
`0087b55afb53b293f4c79136423ff607cab21f2325bbfc78b204947b4001c2a6`, and
`9a0c2576398272b486fb3c1a4c523157369da1d00349cadebdcf0c316d0824df`; the
Editor image identity is `871c86da6b6810307dc201297d8411f2b2f7eec7e4c3e150f0aa881f8c89afe2`.
The reports and binaries remain local; hashes are provenance pins, not a
public reproduction package.

The independent Mac Edit 2.27 trace resolves a different source for the same
H5EP offsets. Its writer serializes `Memory+0x18` and `Memory+0x1c` at file
offsets `0x10` and `0x14`. The `Memory` constructor initializes `+0x18` to
`0x00140005`. `Memory::Init` skips the mapping when its communication argument
is null. Otherwise `L6GBCIComm::GetDeviceID` at `0x10001afc8` returns zero
for a null provider pointer, or calls `0x10001a620`, which reads the 16-bit
field at provider `+0x10a`. A zero result
keeps the default, recognized nonzero results map to editor-internal 32-bit
values, and an unrecognized nonzero result stores `0xffffffff`. The mapping
switch and tables are at `0x10006ea0c–0x10006ed3d`; for example, provider value
`0x4241` maps to `0x00210001` and `0x5741` maps to `0x00190014`. This chain
joins only the comm provider's stored field to the editor's internal switch; it
does not assign that value a USB, firmware, or physical product namespace.
AppShell's static provider-selection path calls the same getter and reads the
same provider field (`0x1000024a5–0x1000024ba`), but this source was not executed
and does not establish a connected unit. The paired `+0x1c` value is filled
from a firmware-version call's successful result, or remains zero on error.
This trace used the x86_64 Mac Editor 2.27 executable (SHA-256
`34148643512ad6fc7e8415cfa10eb767d93d0aa457fd3c517b908677129d1ee0`), extracted
statically from the retained DMG (SHA-256
`7988e77f8ae615b5bd081893c64f582fa0f38a84ad5f6be88a8643b820f74e8e`). The
coordinates above are original executable virtual addresses; no executable
was launched.

Mac `Patch::ReadFromStream` delegates to its H5EP reader, which reads 40 header
bytes, byte-swaps all ten words, checks only H5EP magic and version 1, then
reads and validates the 4096-byte body. It ignores words at `0x08` through
`0x24`, including the two `Memory` context words. The shared Rust offline
session interface now imports the H5EP/H5ES/H5EB file group, extracts child
presets, supports the already traced controls, preserves the raw context,
tracks dirty state through the library, and writes non-overwriting copies. Its
summary labels the file family separately and reports physical target
applicability as unknown. A PODxt FORM tone is rejected by the HD Edit library;
no device-profile capability is promoted. Synthetic coverage checks
default-like, mapped-like, and arbitrary unknown context values as opaque file
data; it does not emulate or verify the vendor's mapping. The existing HD Edit
window now routes import, extraction, supported control edits, and copy-save
through the shared Session interface; this closes the concrete gap between the
standalone window and common library boundary. This header trace establishes
no additional model/control or audio contract; broader admitted Editor-source
investigation remains open under criterion 1.

The five control edits are intentionally narrow. In the pinned Editor image,
`FUN_00411130`/`FUN_004127e0` resolve the first row matching the parameter key;
the row flag is passed into widget assignment, and `FUN_00407ef0` gates the
write callback through `expc` before `FUN_0040a610`. The complete assignment
state path is unresolved. For each of the five statically joined controls,
Rust therefore admits only a zero row flag and an exact integer-percent float value, preserves the remaining row bytes, and
rejects nonzero/unknown flags without mutation. This is a conservative offline
editing rule, not proof that a physical device or original editor accepts the
result.

### Criterion-to-operation boundary

The admitted evidence was checked against the shared operations before adding
more HD500X behavior. The result is a bounded offline file feature and explicit
unsupported states for the other product operations; physical recording,
flashing, and full editor parity are not prerequisites for offline progress.

### Validation on the reviewed implementation head

The four configured exact-head checks passed on
`9bb4d617dcac0f4c50209ae06b53913a302b4929`: all-features
(`4611dc7c-154d-46a8-afcf-4210db78f3ce`), GUI/USB
(`37d0e7ac-edef-446b-a7d5-41a4356a0909`), Clippy
(`23e455c9-0a1b-4490-9298-8a8beebd5b63`), and formatting
(`58b79dbc-7f7e-415c-9f96-16658c10cd59`). Each functional profile passed
277 tests: 223 library, 28 GUI, and 26 integration. GitHub Actions run
[44510026483](https://github.com/guirossibrum/VariaxWorkbench/actions/runs/44510026483)
passed Linux, macOS, and Windows jobs on that same implementation head.
This documentation refresh changes no product code; these results are
reported for their recorded head rather than attributed to the later docs-only
commit.

The Screamer implementation at `d2f625637c6a10c28576e6aebb5912bc531e3dde`
also passed all four configured focused checks: all-features
(`eae4fa8c-9ed5-44b9-a5c6-744e22562c0a`), GUI/USB
(`a568ad1e-8dd9-482e-a1d0-91ab3164344a`), Clippy
(`7b67a681-3437-49fc-a14a-fe407323cf85`), and formatting
(`395bb495-d6be-4504-b818-167a2c82f769`). Each functional profile passed
279 tests: 225 library, 28 GUI, and 26 integration. These results apply to
the Screamer implementation head; no GitHub Actions run is claimed for it.
The review-requested test-only additions to rejection and lifecycle coverage
are not covered by the `d2f6256` run. Their current-head result is recorded
through the PR and coordinator handoff, avoiding a docs-only head change.

| Operation | Shared entry point and current result | Product-specific evidence and remaining relation |
| --- | --- | --- |
| Import, inspect, extract, edit, save HD Edit files | `Session::import_hd_editor_file`, `extract_hd_editor_preset`, the four individual Octave Fuzz operations, the closed twelve-target `replace_octave_fuzz_with_admitted_defaults`, separate closed eight-target dynamics/FX and reverb batches, selected type-1/numeric setters, and `save_hd_editor_copy` use the offline file library. 444 selected controls across 143 descriptor model IDs use model/key gates, canonical integer grids and four-byte-only writes. | Editor 2.27 file-group, row type/key, model descriptor, widget-constructor, MPRE/Screamer/SFUZ/Noise Gate, dynamics/FX and reverb initializer joins support these bounded paths. The previous three replacements passed exact-head focused checks on `a2fc16839d18066866e9522a74297a9ef8d2b491` (280 tests/profile: 226 library, 28 GUI, 26 integration); retained configured-run logs for head `da3e9763afbf47c706b6d69997830875c44a4b33` report 358 tests per functional selection (273 library, 59 GUI, 26 integration), with Actions run 44685712396. The twelve-target distortion/fuzz and reverb batches pass all four configured focused checks on implementation head `979aba7bc04f4e135b9bc8e95e25ef4c43daee68` in run `4a575fd1-4511-46a0-8bc7-9decdec0694d` (360 tests per functional selection: 275 library, 59 GUI, 26 integration). The operations validate the old model, validity/enable/count bytes, complete required key prefix and recognized marker bytes before staging. The three five-row transitions change the model word, five ordered key/zero-value rows and count 5; Noise Gate and the two-row dynamics members change the model word, ordered key/zero-value rows and count 2; the reverb batch writes four ordered key/zero-value rows and count 4; each clears only first marker bytes. Other bytes remain preserved. The 364 type-1 rows use the shared primary editor widget grid; the 80 numeric bounds are primary-widget integer arguments, not physical units or defaults. The active tag `0x1B` entry admits only Vintage Pre model `0x020C000E`, key `0x3F100005`, primary range 0..15,000 and normalized float conversion. The separate EDI range and post-write UI callback are not included. These joins do not establish that H5EP identifies the physical HD500X. The Windows writer reads context `nested+0x2c` into header word 2, but the bounded caller, constructor, reader, and setter joins did not find the store or initializer for that exact field. |
| Select an HD500X audio route | `Session::select_record_route` remains `Unverified` for the HD500X; the PODxt-only planner is not reused and no route plan is admitted. Offline snapshots can expose caller-supplied descriptor metadata and explicit interface/alternate selection only. | Driver text supplies match IDs, interface roles, 48 kHz/24-bit defaults, and static configuration/interface/endpoint-to-pipe construction. Product-qualified descriptor bytes, returned lengths, endpoint format/timing, negotiated state and callback-to-route join remain unknown. Static source analysis is not device behavior. Device capture/playback remain `Locked`. |
| Inspect HD500X firmware offline | `Session::inspect_extension_firmware` performs bounded FORM/L6FF structure inspection for the HD500X session and returns declared header values, generic catalog classification, image digest/length, checksum result and region count. `physical_target` remains `Unknown`; this is not target acceptance. | The owner-supplied P25-2.62.00 PHF is task-scoped and its original release declaration is available. The existing Rust reader parses it as `0x00140005` / `0x02620000`, completes zlib decompression and MD5 comparison, and reports one covering region; the Rust offline product catalog classifies `0x00140005` as unknown. Central's metadata `id` mapper maps the same number to “POD HD500X”; separately, parser callback `0x101f3e70` reads a descriptor ID, factory `0x101f50e0` constructs the `0x00140005` object family, then that callback invokes the FORM/HEAD reader `0x101fe200` and loader `0x101f8af0`. The preserved traces do not show the PHF HEAD +8/+4 values being compared with that metadata ID and a product version. The resolved HEAD comparator `0x101aa540` instead compares HEAD +8 with a handler value supplied by an owner field whose observed producer yields `0x00200001..=0x00200007`; no join connects that handler to the `0x00140005` factory object or offline update path. The filename, release label, numeric match and adjacent call sequence do not by themselves settle that consumer relation. |
| Plan maintenance | No HD500X maintenance plan is registered. Read-installed-version, flash, reset, install, and bind operations remain `Locked` for every profile; the offline capability matrix does not promote static image inspection into a plan. | The available listing, driver-match evidence, and statically inspected PHF do not define a product-qualified maintenance sequence or join the image header consumer to the product. A release manifest plus an independently admitted maintenance protocol/source would be needed even for an offline plan; no physical operation is authorized here. |

This matrix records the current offline boundary, not a promise that the listed
missing joins are sufficient for physical compatibility. The exact H5EP writer
field producer remains a separate source join; a Mac field with a similar role
does not resolve the Windows object's producer or semantics. Generic PHF
inspection does not classify its declared product for HD500X, authenticate the
image, validate a connected unit, or authorize flashing.

The bounded enable flag is part of the current Session/library/UI surface. It
does not establish a physical target from the selected profile or opaque H5EP
context words, and it does not broaden the existing finite default operations.

### Issue #32 acceptance status

| Original acceptance criterion | Current status |
| --- | --- |
| Establish HD500X identity, editor/driver/firmware, preset/model/effect and audio evidence from primary sources. | **Partial.** Static Editor file-group association and a bounded writer/reader trace are recorded. Driver text matches USB `0x0E41:0x4159`, with the Mac audio personality on interface 0 and bulk personality on interface 1; the Advanced Guide names a processed stereo host feed, **1-2 Main Out**, plus playback return and 48 kHz native processing with documented conversion rates. This does not supply the device's USB audio descriptors/endpoints or connect them to driver callbacks, formats, and selected identity. The Windows writer reads nested context `+0x2c` into H5EP header word 2, but its producer and consumer relation to a product/profile are unknown; the independent Mac `Memory+0x18` default does not join that field to a physical identity. The PHF parser/loader and comparator traces do not establish the applicability consumer join. Product attribution, complete model/effect catalog, firmware applicability, product-qualified route and maintenance sources, and physical identity remain unresolved. |
| Implement an independent offline backend integrated with shared interfaces and tests. | **Partial.** The shared offline Session/library interface and GUI import bounded H5EP/H5ES/H5EB files, extract children, preserve context and save new copies. They edit all 364 source-identified primary type-1 rows plus 80 selected non-type-1 numeric controls across 143 descriptor model IDs with canonical-grid and byte-preservation tests, and expose four typed Octave Fuzz replacements, closed twelve-target distortion/fuzz and eight-target dynamics/FX and reverb default batches, the one-byte FX enable/disable operation, and four exact type-9 three-choice model/key rows: `0x020A0014/0x3F100004`, `0x020A0010/0x3F100004`, `0x020A000F/0x3F100004`, and `0x020A0012/0x3F100003`. The type-9 setter requires an explicit file slot, valid/enable/count/assignment-marker guards, a unique existing key, finite current value and complete-candidate reparse; its GUI stages per entry/slot and applies or discards explicitly. Expanded synthetic dirty-state, extracted-child isolation and GUI lifecycle tests cover the admitted catalog. All four configured focused checks pass on implementation head `979aba7bc04f4e135b9bc8e95e25ef4c43daee68` in coordinator run `4a575fd1-4511-46a0-8bc7-9decdec0694d` (360 tests per functional selection: 275 library, 59 GUI, 26 integration); this verifies the offline software paths only. The HD500X session also exposes generic bounded FORM/L6FF inspection without applying header identity to a physical profile. The new profile-gated Windows configuration snapshot parser accepts only caller-owned completed bytes and explicit index/value/interface/alternate selectors, and returns immutable unverified/locked metadata; twelve synthetic tests cover normal selection and malformed/boundary/identity/profile cases. Current worktree validation is `cargo test --offline --locked --all-features` (390 tests: 305 library, 59 GUI, 26 integration), Clippy with `-D warnings`, formatting, and `git diff --check`; these are offline software checks, not device evidence. Product-qualified route planning and maintenance remain unavailable; other type-family semantics, physical recording and original-editor parity are not implemented. |
| Keep HD/JTV separate from PODxt/original Variax; prohibit cross-family conversion, flashing and live operations. | **Met as written.** Profiles remain separate; no cross-family conversion, upload, flash or live path is exposed, and hardware access remains locked. This criterion does not establish physical compatibility. |

Issue #32 remains open. Synthetic tests do not complete source-identification,
device-compatibility or physical-safety criteria.

### Bounded next source-led steps for criteria 1 and 2

The following gaps and searches reuse the already admitted static Editor,
Central, driver, manual and PHF evidence. They do not require vendor execution,
new downloads, live traffic or publication of private analysis.

1. **Stored product context producer.** The bounded Windows Edit 2.27 trace
   followed `FUN_0040dd80` → `FUN_00410730` → `FUN_004108f0`, including the
   write from nested `+0x2c` to H5EP header word 2 and the reader
   `FUN_00410a50`; constructor/store, profile relation and reader comparison
   remain absent. The separate Central product key `0x00140005` has no proven
   join to this field. The Mac trace establishes a different writer source,
   `Memory+0x18`, and its default, but does not fill the Windows producer gap.
   Next, perform a bounded backward dataflow/xref search from Windows nested
   `+0x2c` stores and constructors, and a forward search from the value into
   product/profile selection and the H5EP reader. Stop if the already retained
   source has no store or comparison. The exact missing fact is the producer
   and product-qualified meaning of nested `+0x2c` / H5EP word 2, joined to the
   consumer that accepts or rejects it.
2. **Firmware applicability consumer join.** The offline Rust parser returns
   the P25 sample's declared header values, while the Rust product catalog
   still classifies `0x00140005` as unknown. Existing Central traces include
   descriptor parsing, the `0x00140005` factory object, FORM/HEAD reader,
   loader and a HEAD comparator, but do not join the PHF HEAD +8/+4 comparison
   to that product object and its version. Next, trace the retained
   `0x00140005` object through its reader/loader to the exact version and
   product applicability checks, then compare those fields with the offline
   parser's declared ID/version/region semantics. The missing fact is the
   product-qualified consumer decision for the PHF header (including which
   identity and version fields it checks); nearby call order, release label,
   or matching numbers alone do not establish it. If retained source cannot
   show that join, further source acquisition requires prior owner permission.
3. **Product-qualified route and maintenance evidence.** The retained static
   driver trace now follows device/configuration descriptor requests, the
   configuration-value-1 predicate, the parser call bridge, configuration
   request construction, selected endpoint-to-pipe mapping, and alternate
   interface selection. It corrects the earlier narrow claim that executable
   parser/configuration callsites were not proven; the private source graph and
   provenance erratum preserve that history. These callsites do not include
   actual descriptor bytes, successful selection, endpoint format/timing,
   callback-to-route semantics, or audio state. The Advanced Guide supplies
   historical processed-routing descriptions and rates, not that missing join.
   No HD500X maintenance plan or source-backed sequence is registered, and
   version/flash/reset/install remain locked. The exact missing evidence is a
   product-qualified offline USB descriptor set joined to audio callback/format
   semantics, plus a product-qualified maintenance/applicability source. Any
   new official-source download requires prior owner permission; do not contact
   a device or open an audio stream.

These unresolved joins keep criterion 1 **Partial**. Criterion 2 remains
**Partial** because the tested Session/library/GUI backend is connected for
offline file operations, but does not provide a verified HD500X route or
maintenance implementation. Add only source-supported product-qualified
adapters after the joins above are established. Criterion 3 remains met only
for family separation and prohibited-operation boundaries. The implementation
and 360-test exact-head result do not complete parent issue #32, do not accept a
proposed child delivery, and do not authorize hardware operations.

## Independent files were measured and do not name the product

No original Edit application or installer was executed. A public author page,
`https://www.jzab.de/content/pod-hd-preset-tool/`, returned HTTP 200 on
Mon, 16 Nov 2026 05:07:21 GMT, 23665 bytes, SHA-256
`84b3ba20ae3bbb407ac08b5f0220cd028c4abe290d96eea62cc7496cc8ce82e5`.
That page links `https://github.com/johanneszab/podhd/` and its releases.
The local no-checkout clone is pinned at
`58e95d5b514b44ae667dd5463ec63c8bafa6735a`. Its `LICENSE` file is the GNU GPL
version 2 text. `src/mainwindow.cpp` at that commit is SHA-256
`6656f6a6cfa4304b6a85164f9a3437c6bcf00b631809c82b1b582b77f0dfc597`.
None of that conversion code is copied here. The source was not built or run.
It is not an original POD HD500X Edit oracle.

The same commit's file filters name `.h5e` and `.h5s`. The fetched files use
`.5xe` and `.5xs`. Those suffixes are not a product id.

Four files were fetched from
`https://www.foobazaar.com/podhd/patches/HD500X/` on 2026-11-16. The copies
remain in an ignored local location that is not published. Tests do not reopen
them.

| File | Bytes | SHA-256 | Fetched |
| --- | --- | --- | --- |
| `7S_Das_Pod_L.5xe` | 4136 | `4e651fe1830952993ff803720a566e76587a367159a4d774ebfd8843edeee797` | Mon, 16 Nov 2026 04:59:41 GMT |
| `BS_Clean_L.5xe` | 4136 | `d13d20d1fca31bbc699fde60be6c7af3ae6e5ed2a9aa25242c480469adb50714` | Mon, 16 Nov 2026 04:59:42 GMT |
| `CL_ChmpCln_N.5xe` | 4136 | `ca1e4f5dc81c2c78ffbe1fcee1878f102f2cf004877d0733f9748f0043691176` | Mon, 16 Nov 2026 04:59:42 GMT |
| `MAB_Final.5xs` | 264782 | `bcf81c9a495e959129e967c0840fc57ad1714903b20073eb9844b72997e1f400` | Mon, 16 Nov 2026 04:59:42 GMT |

Each `.5xe` file is 4136 bytes and begins with ASCII `H5EP`. The three directory files have byte 0x0b equal to 0x2e. At offsets `0x0b`, `0x0c`,
`0x0d`, `0x13`, `0x14`, and `0x15` they contain `2e 02 26 06 02 62`. The
pinned source writes those six values in the branch named `ProX`. The source comment at offset 0x0b labels `0x2e` as HD ProX and `0x2d` as HD 500X. Neither label is registered. The directory name and the .5xe suffix do not prove a POD HD500X product.

The `.5xs` file is 264782 bytes and begins with ASCII `H5ES`. Its header byte
0x17 is `0x2d`. That offset is not the preset offset 0x0b. The header byte at
0x0b is `0x05`. Sixty-four `H5EP` records start at offset 56 and repeat every
4136 bytes. `56 + 64 * 4136 + 22 = 264782`. Each embedded record has byte 0x0b
equal to `0x2d`. The six offsets above contain `2d 02 26 05 00 00` in every
embedded record. The source branch named `500X` writes `2d 02 26 05 02 62`,
so offsets `0x14` and `0x15` differ. The embedded records are not treated as
that branch's output.

`preset_container_recovered`, `model_ids_recovered`, and `effect_ids_recovered`
remain false as product-admission flags. Static Edit resources and writer paths
support the bounded file-group and one-control implementation above, but do not
register a product-attributed device schema or complete model/effect catalog.
`Session::open_pod_preset` for the HD500X profile still returns `Unverified`;
the separate offline library does not change that identity gate.

## What remains open

The unauthenticated Edit 2.27 readeula HEAD requests redirected to login, and
the release-id directory HEAD requests returned 404; those public routes did
not supply their listed payloads. Owner-supplied private Editor/PHF/model-default
and firmware-image materials have since been statically examined. They remain
private and are not published in this report. This supersedes the earlier
acquisition-limit inference, while provenance, public availability, target
attribution, and applicability remain separate questions. This crate does not
store credentials, retry the routes already requested, or flash release 6260.

An admitted product-specific preset format, supported model/effect/default
schema, semantic editing, firmware release/product applicability, installed
versions, and USB-audio routing beyond INF defaults remain unresolved. Issue
#32 stays open. Passing these tests does not authorize enumeration, streaming,
flashing, or a driver install.

## Exact type-10 two-choice file operation

The scoped coordinator admission for PR #109 records two source-qualified Edit
2.27 associations for descriptor type `0x0A`: model `0x020A0010` with key
`0x3F100003`, and model `0x020A000F` with that same key. Both admit only choice
indices stored as IEEE-754 words `0x00000000` and `0x3F800000`; labels remain
neutral. The exact pair list is closed. It is not a generic type-10 catalog, a
descriptor-to-file-slot mapping, or a POD HD500X product/device identity. Both
models have a separate type-9 key `0x3F100004`; those bytes and staged values
remain independent.

The offline API reads unknown finite words losslessly and reports non-finite
words without normalization. A write requires an explicit H5EP FX slot, the
exact model/key, valid nonempty block, canonical enable byte, row count 1–12,
one matching key across all twelve rows, an in-count target row, zero target
assignment marker, and a finite current value. It clones, patches only the
four-byte big-endian value and reparses before publishing. No-op requests pass
the same guards. Complete synthetic vectors and the all-slot/representative-row
matrix verify bytes outside the target word, including a same-model type-9 row
and opaque suffix for both admitted models. These are authored test data and
expected file outputs, not captures or claims of physical applicability.

The POD HD500X extension session gates the operation; GUI staging does not
mutate the library. Apply and discard are explicit, and pending type-9/type-10
choices remain independent for the same file/slot/model. This establishes only
the admitted offline file operation. It does not resolve the editor's indirect
listener/callback effects, full UI/runtime parity, labels, units, defaults,
physical compatibility, or preset-product attribution; issue #32 remains open.

## Exact type-11 five-choice file operation

The scoped admission for PR #109 records four Edit 2.27 associations with
descriptor type `0x0B`: model/key pairs `0x020A001E/0x3F100002`,
`0x020A001E/0x3F100003`, `0x020A001D/0x3F100001`, and
`0x020A001D/0x3F100002`. The API requires a closed typed control identity that
includes both model and key. Each control accepts only neutral Choice 0–4,
stored as the exact big-endian float words `00000000`, `3E800000`, `3F000000`,
`3F400000`, and `3F800000`. This is a discrete choice operation, not an
arbitrary normalized-float setter. Descriptor ordinals 95 and 100 are not file
FX slots; labels, units, defaults, and physical model identity remain unknown.

The offline writer uses the established standalone H5EP v1 guards, an explicit
FX slot, the exact model/key, a valid block, canonical enable, count 1–12, one
matching key across all twelve rows, an in-count target with a zero assignment
marker, and a finite current word. It validates before same-word no-op, clones
and reparses the candidate, and changes only the selected value word. Unknown
finite imports remain lossless until an explicit choice; non-finite values
reject mutation. Synthetic complete vectors for both models contain both keys
and pin every choice output independently.

The GUI displays both key-labelled controls for either admitted model. Stages
are keyed by entry, slot, model, and control key; both Apply orders prove that
the sibling stage remains exact, and both Discard directions retain the other
stage. Keep-editing preserves both stages on either model. For each of the four
associations, failure testing stages the target and sibling through the visible
choices, saves a baseline, creates dirty state by applying the sibling, makes
the target marker invalid without changing model identity, and clicks the
rendered Apply. The failed Apply preserves bytes, dirty state, and both exact
pending records; revert restores the saved source. The implementation does
not reproduce unresolved owner-context side effects, infer product/slot
identity, or establish physical applicability. Correction head
`a31bbbe9cabf3a36690c695106222a4e402ee2d4` passed all four configured exact-head
checks in coordinator run `c81785fb-4640-472b-a36b-1604730460ec`. Issue #32
remains open.

## Exact type-12 two-choice file operation

PR #109 separately admits only model/key `0x020A001E/0x3F100004` for
descriptor type `0x0C`. Its closed API accepts neutral Choice 0/1 and writes
the exact BE float words `00000000` / `3F800000`; labels, units, defaults and
physical meaning remain unknown. The writer uses standalone H5EP v1 and an
explicit FX slot 0–7, with the same valid-effect, canonical-enable, row-count,
unique-key-across-all-12-rows, in-count target, zero-marker, finite-current,
guard-before-no-op, clone/patch/reparse rules. Unknown finite words are read
losslessly and non-finite words reject edits. It changes only the selected
four-byte value word.

For model `0x020A001E`, type-12 key `0x3F100004` remains independent from the
existing type-11 keys `0x3F100002` and `0x3F100003`. The GUI stages all three
independently, processes each before quit's dirty-file decision, and preserves
other stages on Apply or Discard. Complete synthetic vectors retain both
type-11 words and opaque suffix bytes. This does not establish complete UI or
callback parity, physical applicability, product attribution, or a vendor
preset observation. Local validation passes all 335 tests (259 library, 50 GUI, 26 integration), Clippy with `-D warnings`, formatting, and `git diff --check`. All four configured focused checks pass on implementation head `979aba7bc04f4e135b9bc8e95e25ef4c43daee68` in run `4a575fd1-4511-46a0-8bc7-9decdec0694d` (360 tests per functional selection: 275 library, 59 GUI, 26 integration). Issue #32 remains partial and open.

## Static-derived type-0x0D four-choice file operation

PR #109 separately admits only the static-derived candidate model/key
`0x020A001D/0x3F100003` for descriptor type `0x0D` (decimal 13). The distinct
descriptor type `0x13` (decimal 19) candidate is documented below. A closed neutral enum
permits only Choice 0–3 and stores BE binary32 words `00000000`, `3EAAAAAB`,
`3F2AAAAB`, and `3F800000`. These words follow the static callback's
intermediate binary32 step spill before its index multiply; they are not a
historical runtime control-word validation. Choice labels, units, defaults,
physical meaning, and actual preset presence remain unknown.

The writer is restricted to standalone H5EP v1 with an explicit FX slot 0–7.
It checks the exact model/key, valid effect, canonical enable byte, count
1–12, one matching key across all twelve rows, in-count target, unassigned
marker, and finite existing word before even a same-word no-op. It clones,
patches only the selected value DWORD, and fully reparses before replacement.
Unknown finite words load losslessly; non-finite values display as raw words
and reject edits. H5ES/H5EB parents must be extracted first and remain unchanged.

The GUI stages by entry/slot/model/control, with explicit Apply and Discard.
The model `0x020A001D` retains its two independent type-11 controls at keys
`0x3F100001` and `0x3F100002`; all three stages coexist and are resolved before
the quit dirty-file prompt. Corrected synthetic checks prove the same-word
guard rejection, a trailing duplicate outside count while the target remains
inside it, exact stage records through Apply/Discard and quit, and the lifecycle
through slot/model/entry invalidation, cancelled and successful Open, save
collision, save/reopen, and revert to the saved baseline. Local validation
passed at the type-0x0D correction head: 343 tests (262 library, 55 GUI, 26 integration), Clippy with
`-D warnings`, formatting, and `git diff --check`. The type-0x13 GUI correction
passes 350 tests (265 library, 59 GUI, 26 integration), Clippy, formatting, and
`git diff --check`; all four configured focused checks pass on current exact
head `979aba7bc04f4e135b9bc8e95e25ef4c43daee68` in run
`4a575fd1-4511-46a0-8bc7-9decdec0694d` (360 tests per functional selection:
275 library, 59 GUI, 26 integration). This remains an offline file operation
only. The indirect owner-context effects and complete editor/runtime parity are
unresolved, and issue #32 remains partial and open.

## macOS 7.6.8 audio request validation

The pure Rust `rig::hd500x_audio` validator records source-declared request
constraints from the macOS Line 6 Audio-Midi Driver 7.6.8 package, SHA-256
`48099370936bea11e09b9d8ee4828e2c9050dd1a1da1586828b7f5a72b559436`. The
declared scope is HD500X USB identity `0x0E41:0x4159`, configuration 1, audio
interface 0, a separate bulk interface 1, requested alternate setting 1, one
input and one output stream, two channels per stream, requested rates 44100,
48000, 88200 or 96000 Hz, and setup-format value 24. This value is a request
predicate; it does not define sample packing, wire encoding, byte order,
alignment, or endpoint/channel mapping. The source-selected internal engine
branch is provenance only and does not establish equivalence with another
product or driver family.

The shared Session entry point validates these semantic inputs and can assess
only synthetic status for alternate-setting selection, two ordered generic
pipe lookups, and two ordered transfer preparations. Missing and failed
statuses are explicit; synthetic success is never hardware readiness. Runtime
results, actual negotiated format, endpoint topology, stream behavior, and
audio equivalence remain unknown. `SelectRecordRoute` remains `Unverified`,
and device capture/open remains `Locked`. No OS audio API is used.


## Static-derived type-0x13 eight-choice file operation

The bounded offline candidate is descriptor type `0x13` (decimal 19), model
`0x020A0011`, key `0x3F100003`. Its closed neutral `Choice 0` through `Choice 7`
values write the static-derived big-endian binary32 words
`00000000`, `3E000000`, `3E800000`, `3EC00000`, `3F000000`, `3F200000`,
`3F400000`, and `3F600000`. This exact association is supported by retained
static source analysis; it is not a runtime or physical mapping claim. The
source runtime row using the same key under a different descriptor/model is not
joined to this control. No localized names, units, default, or physical effect
are inferred.

The Rust operation accepts only standalone/extracted H5EP v1 files and checks
the exact model/key, slot validity, canonical enable, row count 1..=12, unique
key across all twelve rows, target row in count, and unassigned row marker before
a guarded no-op. It changes only the selected four-byte word in a clone and
reparses. Unknown finite words remain readable, non-finite words remain raw and
lossless but cannot be edited, and H5ES/H5EB parents are not direct edit targets.
GUI selection is staged until explicit Apply; Discard does not change bytes.
Parent and sibling isolation is checked offline. The candidate does not establish
physical applicability, labels, units, editor parity, or device safety.

Rendered GUI regressions cover the type-19-specific quit paths from a clean
stage-only entry: Apply advances to the dirty-file decision, Discard and
Keep-editing retain their expected pending state, and a rejected Apply keeps the
stage and window open. A separate failed-Apply case starts from a saved baseline
with an independent dirty edit, stages through the actual type-19 combo, and
checks the exact pending record, complete bytes, parsed state, dirty flag and
saved baseline before reverting. Lifecycle cases assert the pending record before
slot/model/entry changes, canceled and successful Open, save collision and
success, saved-copy reopen, and revert to the successful-save baseline. These
cases do not imply full editor parity or physical applicability.
