# Line 6 editor map

[#480](https://github.com/guirossibrum/VariaxWorkbench/issues/480) maps each
device in the local supported inventory, and the new families named on that
issue, to the original Line 6 editor. The inventory file is
`supported-devices.txt` (176 rows). `supported_devices.txt` is a name list
with aliases; those aliases are grouped at the end and are not extra devices.

This page records where a local copy already sits. It does not download
anything. "Last version" means the version printed by a local plist, manual,
or installer filename. A later public build was not checked.

## How to read a claim

**Static** is a string, version key, USB id, file hash, or directory name
read from a local file. **Inferred** is a grouping, a host identity, or a
comparison. **Unverified** is a payload, a physical behavior, a picture that
was not opened, or any "latest Line 6 release" that this pass did not open.

Local trees cited below stay uncommitted. Paths are under `analysis/`,
`vendor/installers/`, and `~/Downloads`.

## Owner decision on GearBox (#479)

The owner decided on 2026-12-01:

- GearBox is the editor for POD X3 and PODxt devices.
- PODxt, PODxt Live, and PODxt Pro still follow Line 6 Edit 3.06. Differences
  are recorded here.
- TonePort, POD Studio, and GuitarPort are computer-side modeling interfaces.
  They are deferred with [#96](https://github.com/guirossibrum/VariaxWorkbench/issues/96)
  and [#99](https://github.com/guirossibrum/VariaxWorkbench/issues/99). They are
  not editor targets.

The local GearBox 3.7 guide says the same split in its own words. **Static.**
"The GearBox 3.7 software is designed to work with all Line 6 TonePort,
GuitarPort, POD X3, and PODxt hardware." TonePort and GuitarPort do their DSP
on the computer. POD X3 and PODxt do their DSP in the hardware. The printed
hardware list is TonePort UX1, UX2, UX8, KB37, DI, and GX; GuitarPort; POD X3,
POD X3 Live, and POD X3 Pro; PODxt, PODxt Live, and PODxt Pro.

Source: `analysis/extracted/applications/gearbox-3.72/macOS/gearbox-3.72-mac/GearBox/Documents/GearBox_Help.pdf`,
title "Line 6 GearBox 3,7 User Guide - Rev. C", 223 pages. The Mac bundle
`CFBundleShortVersionString` is 3.72 (`com.line6.gearbox`). The guide's
compatibility line names Mac OS X 10.4 and 10.5 and Windows XP, and says the
3.7 application is 32-bit and was made compatible with 64-bit Windows.
**Static** text. That line is not a test of which later systems the 3.72
binaries run on.

## Where a copy was looked for

Searched, and not downloaded from:

- `analysis/extracted/applications/` and `analysis/decompiled/applications/`
- `vendor/installers/`
- `~/Downloads`, including `line6-pod-hd500x/` and `line6-podxt-live/`

Decompiled application directories present: GearBox 3.72, Helix Stadium Native
1.4.1, Line 6 Central 1.06, Line 6 Edit 3.06, Line 6 License Manager 1.16,
Line 6 Monkey, Line 6 Updater 1.28, POD Farm 1.12 and 2.58, POD HD500X Edit
2.27, Spider V Remote 2.01 and supporting tools, Variax Workbench 1.75,
Workbench HD 2.15. There is no directory named HX Edit, POD HD500 Edit, POD HD
Pro Edit, or POD HD Pro X Edit.

## POD HD500, POD HD Pro, POD HD Pro X, and Edit 2.27

POD HD500, POD HD Pro, and POD HD Pro X do not have their own editor
applications in the local archives. The local POD HD500X Edit 2.27 build does
not present itself as their editor.

What that build does say, **static**:

- Mac `Info.plist`: `CFBundleShortVersionString` 2.27,
  `CFBundleIdentifier` `com.line6.podhd500xedit`, documents `.5xe`, `.5xb`,
  and `.5xs`, each named "POD HD500X Edit".
- The Windows installer INF shipped inside HD500X Edit binds one device:
  `USB\VID_0E41&PID_4159`, `DeviceName="POD HD500X"`. Path:
  `analysis/extracted/applications/hd500x-edit-2.27/Windows/hd500x-edit-2.27-win/Tools/Driver Archive/POD HD 500X/l6PODHD5SE.inf`.
  The same PID and name are in the separate 4.2.7.7 driver archive's
  `POD HD 500X/l6PODHD5SE.inf`.
- The Mac binary's ASCII product strings contain "POD HD500" only as the
  prefix of "POD HD500X" (61 and 61). The phrases "POD HD Pro" and "Pro X"
  occur 0 times. Raw two-byte PID counts inside that binary are too common to
  be a device table and are not used here.
- The bundled manual, "POD HD500X Edit User Manual.pdf", 39 pages, 6,632,828
  bytes, title page "POD HD500X EDIT / PILOT'S GUIDE". A text extract has 0
  uses of "POD HD500" that are not the X name, 0 uses of "Pro X", and 0 uses
  of "Helix". It mentions "POD HD Pro" once: connect the guitar to the VDI
  jack on the back of POD HD500X, connect POD HD Pro to the computer, and use
  Line 6 Monkey to update the Variax. That sentence is an update instruction.
  It does not say HD500X Edit edits a POD HD Pro.

The other three boxes have their own driver packages, not editor apps.
**Static**, from `analysis/extracted/drivers/drivers-4.2.7.7/Windows/drivers-4.2.7.7-win/Tools/Driver Archive/`:

| Driver folder | INF device name | USB PID |
| --- | --- | --- |
| `POD HD 500` | `POD HD500` | `0x414D` |
| `POD HD Pro` | `POD HD Pro` | `0x4157` |
| `POD HD Pro X` | `POD HD Pro X` | `0x415A` |
| `POD HD 500X` | `POD HD500X` | `0x4159` |
| `POD HD` | `POD HD` | the bean INF `l6PODHDBEAN.inf` |
| `POD HD 300` | `POD HD300` | `0x5057` |
| `POD HD 400` | `POD HD400` | `0x5058` |

Vendor id on the lines read is `0x0E41`. These folders contain drivers. They
do not contain an editor.

Workbench HD 2.15 is a guitar editor that also recognizes the four POD HD
boxes, and a Helix port name, as hosts for a James Tyler guitar. That role is
recorded in [workbench-hd-inventory.md](workbench-hd-inventory.md). It is not
the tone editor for those boxes.

Whether the 2.27 application binary still contains edit code for another POD
HD product was not shown by the names, the INF, or the manual. Shared object
code stays **unverified**. Whether Line 6 ever shipped a separate editor
installer for POD HD500, POD HD Pro, or POD HD Pro X was not established: no
local file names one, and this pass did not look online.

## Editors held locally

Platforms below are the installers and extracted trees on this machine.
None of these original editors has a Linux installer in the places searched.

| Editor | Version held | Platforms held | Several models? |
| --- | --- | --- | --- |
| Variax Workbench | 1.75, from the installer filenames in `vendor/installers/` (`Variax Workbench 1.75.dmg`, `Variax Workbench v1.75 Installer.exe`). A plist was not opened this pass. | macOS and Windows installers. Extracted tree `analysis/decompiled/applications/Variax Workbench 1.75`. | The project reference for Variax 300 and Variax 600. **Inferred** from that standing assignment. This pass did not reopen the 1.75 device table. |
| Workbench HD | 2.15. Mac plist `com.line6.workbenchhd`, minimum system 10.8, documents `.whd` / `.bun` / `.bnk`. | macOS and Windows installers in `vendor/installers/`. | One guitar editor for the James Tyler family. POD HD and Helix are hosts, not edited products. See the inventory. |
| Line 6 Edit | 3.06.0. Mac plist `CFBundleVersion` and `CFBundleGetInfoString`, identifier `line6editapp.L6Line6EditApp`, documents `.l6e` / `.l6b` / `.l6c`. | macOS and Windows installers in `~/Downloads/line6-podxt-live/`. Not in `vendor/installers/`. | Yes. The 13 models audited in [line6-edit-model-coverage.md](../research/line6-edit-model-coverage.md) share this one editor. Several share a class: the three guitar PODxt models, the three Bass PODxt models, the two Vetta II models, and POD 2.0 / POD Pro / Flextone II. |
| GearBox | 3.72. Mac plist above. Guide title says 3.7. | macOS and Windows installers in `~/Downloads/line6-podxt-live/`. Extracted Mac and Windows trees. Not in `vendor/installers/`. | Yes, for the on-board list in the decision section. The computer-side half is deferred. |
| POD HD500X Edit | 2.27. Plist and both installer filenames. | macOS and Windows installers in `~/Downloads/line6-pod-hd500x/`. Extracted Mac and Windows trees. Not in `vendor/installers/`. | The local build names POD HD500X only. See the section above. |
| Spider V Remote | 2.01, from the decompiled directory name and the installer filenames in `~/Downloads` (`Spider V Remote 2.01.dmg` and the matching `.exe`). Its device table was not opened. | Those two installers. | **Unverified** which Spider V rows it edits. |
| POD Farm and POD Farm 2 | 1.12 and 2.58, from their Mac plists. | Extracted Mac trees. Installers in `~/Downloads` include `POD Farm 1.12.dmg`, `POD Farm 2.58.dmg`, and `POD Farm v2.57 Installer.exe`. | Computer-side modeling. POD Farm 2's guide says POD Studio, TonePort, GuitarPort, POD X3, and PODxt are supported for add-on authorization. That does not replace GearBox or Line 6 Edit. Deferred with the interfaces. |
| Helix Stadium Native | 1.4.1, from the directory name and `~/Downloads/Helix Stadium Native v1.4.1 Installer.exe`. Plist not opened. | Windows installer and extracted tree. | A different product from Helix, Helix LT, and Helix Rack. It is not HX Edit. |
| Line 6 Central | Extracted app 1.06 (`CFBundleShortVersionString`). `vendor/installers/` also has `Line6CentralInstaller1.00.exe`. | Mac 1.06 and Windows 1.06 installers in `~/Downloads` and `~/Downloads/line6-pod-hd500x/`. | Updater. Not an editor. |
| Line 6 Monkey | Newest local plist is 1.78. Older copies are bundled in other installers: 1.77 inside HD500X Edit, 1.68 inside POD Farm 2, 1.33 inside GearBox. | `vendor/installers/` has the 1.78 disk image and a 1.77 `.exe`. | Updater. Not an editor. Its pictures are in the [#474](https://github.com/guirossibrum/VariaxWorkbench/issues/474) section. |
| Line 6 Updater | 1.28, from the decompiled directory name and `~/Downloads/Line 6 Updater 1.28.dmg` plus `Line 6 Updater v1.28 Installer.exe`. Plist not opened. | Those two installers. | Updater. Not an editor. No PNG, JPEG, or TIFF was found under an Updater path. |

HX Edit is the editor named for Helix on the issue. No HX Edit installer, app,
or decompile tree was found in the places searched. Its last version is
**unverified**.

## Family map

USB vendor `0x0E41` unless a row says otherwise. L6 ids are the inventory
file's ids. Admission state is the inventory file's own word (`partial` or
`referenced-only`) and is not a new test.

### Variax 300 and 600, and the other Variax guitars

| Device | USB | L6 id | Editor | Local editor |
| --- | --- | --- | --- | --- |
| Variax 300 | not in the inventory file | family `0x00070004` | Variax Workbench 1.75 | Yes. Firmware image held: `vendor/installers/Variax300_3.10.vxf` (also in `~/Downloads`). |
| Variax 600 | not in the inventory file | family `0x00070004` | Variax Workbench 1.75 | Yes. No Variax 600 firmware image was found. The 300 file is not treated as the 600 image. |
| Variax 500, Variax 700 | not in the inventory file | family `0x00070000` | Not established | No. GearBox's guide mentions the Pickup Blend and tone knobs of a Variax 700/705 as controls inside the POD X3 Live/Pro Variax options. **Static** sentence. That is not an editor assignment for those guitars. |
| Variax Acoustic, Variax Bass, Variax Bass 705 | not in the inventory file | `0x00070001`, `0x00070002`, `0x00070006` | Not established | No matching editor device list was opened. |

### Workbench HD guitars and their hosts

One editor, Workbench HD 2.15, covers James Tyler Variax, Variax Standard, and
Variax Shuriken. Model identity is a byte on MIDI product `0x70005`, not a
separate application. **Static** in
[workbench-hd-inventory.md](workbench-hd-inventory.md).

| Device | L6 id | Role |
| --- | --- | --- |
| JTV-69, JTV-89, JTV-89F, JTV-59 | family `0x00070005`, name selectors `0x01`, `0x02`, `0x04`, `0x03` | Guitar models in that one editor. JTV-69 is `partial`. The others are `referenced-only`. |
| Variax Standard | family `0x00070005`, selector `0x05` | Same editor. |
| Shuriken, Shuriken SR-250 | selectors `0x06` and `0x07` | Same editor. The inventory's SR-250 row is selector `0x07`. |
| Tyler Variax | `0x00070005` | The family row, same editor. |
| Variax USB Interface | USB `0x0E41:0x534D`, L6 `0x00700001` | Direct host for Workbench HD. Not a separate editor. |

Firmware held for this family: `vendor/installers/TylerVariax_2.23.vxf`.

POD HD500, POD HD Pro, POD HD500X, and POD HD Pro X are USB hosts in that
same guitar application. Helix, Helix LT, and Helix Rack have no USB id there
and collapse to a port name containing "Helix". Details and the message map
are in the Workbench HD inventory. Their own tone editors are the POD HD and
Helix sections of this page.

### POD X3

GearBox 3.72 is the editor, by the owner decision and by the GearBox guide's
hardware chapters (POD X3, POD X3 Live, POD X3 Pro). One application covers
the three. **Static** guide table.

The Windows driver `l6podx3.inf` in the 4.2.7.7 archive binds three PIDs in
one file: POD X3 `0x414A`, POD X3 Live `0x414B`, POD X3 Pro `0x414C`.
**Static.** The inventory row for POD X3 Pro also lists `?:0x414D`. PID
`0x414D` is the POD HD500 driver name in `l6PODHD5.inf`, and it is the POD
HD500 row in the inventory. The extra `0x414D` on the X3 Pro row conflicts
with those two files. This page does not treat `0x414D` as an X3 Pro id.

L6 ids: POD X3 `0x000C0000`, Live `0x000C0001`, Pro `0x000C0002`. All three
are `referenced-only`. No POD X3 firmware image was found. GearBox document
types are `.l6t`, `.l6c`, and `.l6s`. The guide says POD X3 does not load tone
files made by a Bass PODxt, a Vetta, or a Flextone, and those products do not
load POD X3 tones. **Static.**

### PODxt family, and the rest of Line 6 Edit 3.06

Line 6 Edit 3.06 is the audited editor for these 13 models. Class sharing is
**static** in [line6-edit-model-coverage.md](../research/line6-edit-model-coverage.md).
GearBox 3.72 also names PODxt, PODxt Live, and PODxt Pro, and the owner named
GearBox as an editor for those PODxt devices. GearBox's printed list does not
include Bass PODxt, Bass PODxt Live, Bass PODxt Pro, Flextone II, Flextone
III, HD147, Vetta II, POD 2.0, or POD Pro. That is the coverage difference.

| Model | Java id | USB PID | Editor |
| --- | --- | --- | --- |
| PODxt Live | `0x0003000A` | `0x4650` | Line 6 Edit 3.06 and GearBox 3.72. `partial`. Firmware held: `vendor/installers/PODxtLive_3_01.xtf`. |
| PODxt | `0x00030002` | `0x5044` | Both editors. Owner-supplied `PODxt_3_01.xtf` verified offline. |
| PODxt Pro | `0x00030005` | `0x5050` | Both editors. Owner-supplied firmware `PODxtPro_3_02.xtf` verified offline. |
| Bass PODxt | `0x00030006` | `0x4250` | Line 6 Edit 3.06. Not in the GearBox hardware list that was read. |
| Bass PODxt Pro | `0x00030007` | `0x4252` | Line 6 Edit 3.06. |
| Bass PODxt Live | `0x0003000B` | `0x4642` | Line 6 Edit 3.06. |
| Flextone III | `0x00030003` | not in the inventory file | Line 6 Edit 3.06. External MIDI is **inferred** in the coverage audit. |
| HD147 | `0x00030004` | not in the inventory file | Line 6 Edit 3.06. Same inferred route class. |
| Vetta II Combo | `0x00030008` | not in the inventory file | Line 6 Edit 3.06. |
| Vetta II Head | `0x00030009` | not in the inventory file | Line 6 Edit 3.06. Same Vetta classes. |
| POD 2.0 | `0x00000300` | not in the inventory file | Line 6 Edit 3.06. |
| POD Pro | `0x00000400` | not in the inventory file | Line 6 Edit 3.06. Same POD 2.0 classes. The name list's "POD 2.0 Pro" is this row's alias. **Inferred.** |
| Flextone II | `0x00000200` | not in the inventory file | Line 6 Edit 3.06. Same POD 2.0 classes. |

The inventory also has a bare `Vetta II` row at family constant `0x00030000`.
The coverage audit says that constant is distinct from the two registered
Vetta II ids. Bare `Vetta`, `Vetta Combo`, and `Vetta Head` have no id in the
inventory file. No separate Vetta I editor was found.

**Firmware inventory correction (2026-12-04).** Offline inspection of the
owner-supplied `PODxtPro_3_02.xtf` verified embedded integrity, product
`0x00030005`, and version 3.02. SHA-256 is
`4e9cfb9be7c0c5e9a49182111c1d261ee969a0e899f55e02fd45d4f2a51e8005`.
The file remains local. [Owner scope and evidence](https://github.com/guirossibrum/VariaxWorkbench/issues/499#issuecomment-7414058923)

**PODxt bean inventory (2026-12-07).** The owner-supplied local Downloads
file `PODxt_3_01.xtf` is a `FORM/L6FF` container declaring product
`0x00030002` and version 3.01. Its SHA-256 is
`6412f282fb852812b74889e23473c40e33767361f80e975df84c7c9c82aaa6c5`;
its embedded MD5 matches the decompressed image. This checks file integrity,
not publisher authentication or a connected device's firmware. It is distinct
from the 3.01 Live archive. The image stays local. The [Windows driver
audit](../research/driver-windows-podxt.md) identifies bean and Pro USB IDs
and their shared initialization branch; [macOS declarations](../research/driver-macos-podxt.md)
name configuration 1 and interface 0 for both. Actual endpoint, alternate
setting, MIDI port and checked-release behavior remain unverified. See the
[#487 scope](https://github.com/guirossibrum/VariaxWorkbench/issues/487#issuecomment-7472003236).

No Flextone, HD147, Vetta, POD 2.0, or Bass PODxt firmware image was found.

### POD HD

| Device | USB PID | L6 id | Editor found locally |
| --- | --- | --- | --- |
| POD HD500X | `0x4159` | `0x00140005` | POD HD500X Edit 2.27. `partial`. Flash image held: `~/Downloads/line6-pod-hd500x/P25-2.62.00.phf`. The saved software note in [pod-hd500x.md](../research/pod-hd500x.md) calls Flash Memory v2.62 release 6260. This pass did not re-check that page online. |
| POD HD500 | `0x414D` | `0x00140002` | No editor app. Driver only. |
| POD HD Pro | `0x4157` | `0x00140004` | No editor app. Driver only. |
| POD HD Pro X | `0x415A` | `0x00140006` | No editor app. Driver only. |
| POD HD | `0x4156` | `0x00140003` | No editor app. Driver name "POD HD". The name list's "POD HD Bean" matches the INF filename `l6PODHDBEAN.inf`. **Inferred** alias. |
| POD HD300 | `0x5057` | `0x00140000` | No editor app. Driver only. |
| POD HD400 | `0x5058` | `0x00140001` | No editor app. Driver only. |

The name list also has "POD HD500 SE" and "POD HD Pro SE". No separate USB row
or editor was found for an SE model. Whether SE is another name for HD500X /
Pro X (the driver folders are `POD HD 500X` / `l6PODHD5SE.inf` and `POD HD Pro
X` / `l6PODHDPROSE.inf`) is **inferred** from those filenames and is not a
second device.

### Helix and the later HX products

| Device | L6 id | Editor |
| --- | --- | --- |
| Helix Floor | `0x00210001` | HX Edit, per the issue. Not held locally. Workbench HD can use a port whose name contains "Helix" as a guitar host. That is not HX Edit. |
| Helix LT | `0x00210004` | Same. No separate editor found. |
| Helix Rack | `0x00210002` | Same. |
| Helix Control | `0x00210003` | No editor app found. Central 1.06 has `UpdateGraphic_HelixControl.tiff`. That file was not opened. |
| HX Effects | `0x00210005` | No editor app found. Central has a matching update graphic. Whether HX Edit covers it was not established. |
| HX Stomp | `0x00210006` | Same. |
| HX Stomp XL | `0x0021000B` | Same. |
| HX One | `0x00250005` | Same. |
| POD GO | `0x00210007` | No editor app found. Central has `UpdateGraphic_PODGO.tiff`, not opened. |
| POD GO Wireless | `0x00210008` | Same, `UpdateGraphic_PODGOWireless.tiff`, not opened. |

The bare name "Helix" in `supported_devices.txt` is not a separate inventory
row. No Helix or HX firmware image was found. Searched extensions were
`.xtf`, `.vxf`, `.phf`, `.svu`, `.hxf`, and `.h5f`.

Helix Stadium is not one of these rows. The local app is Helix Stadium Native
1.4.1.

### Computer-side interfaces, deferred

GearBox and POD Farm name these as computer-side devices. The owner deferred
them. No fetch is proposed for them as editor targets.

GuitarPort (`0x0E41:0x4750`, L6 `0x00080001`). POD Studio GX (`0x4153`,
`0x0008000D`), KB37 (`0x4152`, `0x0008000C`), UX1 (`0x4150`, `0x0008000A`),
UX2 (`0x4151`, `0x0008000B`). TonePort DI-Gold (`0x4145`, `0x00080006`),
DI-Silver (`0x4144`, `0x00080005`), GX (`0x4147`, `0x00080008`), KB37
(`0x4143`, `0x00080004`), UX1 (`0x4141`, `0x00080002`), UX2 (`0x4142`,
`0x00080003`), UX8 (`0x4149`, `0x00080009`). Also TonePort GX MKII, KB61, UX1
MKII, UX2 MKII, and the duplicate rows KB37, UX1, UX2, and UX8. UX8's
duplicate row uses PID `0x4155`, which is a different PID from TonePort UX8
`0x4149`. Both stay in this deferred group. The 4.2.7.7 driver archive has
matching driver folders for these interfaces.

### Spider

Spider V Remote 2.01 is local. Its per-model device list was not opened, so
coverage of Spider V 20, 30, 60, 120, 240, and 240 Head is **unverified**.
One firmware image is held: `~/Downloads/SpiderV_30_60_2.05.0.svu`. Central
1.06 has update graphics whose names include Spider V 20, 30, 60, 120, and
240. Those files were not opened.

No editor application was found for Spider IV 15, 30, 75, 120, 150, HD150,
Spider Jam, Spider Valve MkII 112, 212, or HD100. The duplicate spelling rows
(mkII and MkII) are the same inventory ids.

### Products whose editor was not found

These inventory rows have no editor application in the places searched.
Central 1.06 update-graphic filenames exist for some of them. A graphic is
not an editor. The graphic files other than the six opened in the next
section were not opened.

- AMPLIFi, AMPLIFi 30, 75, 150, TT, FX100, Amplifi Desktop, and the separate
  FX100 row (`0x0E41:0x5062`). Central names AMPLIFi 30, 75, 150, FX100, and TT.
- Catalyst, Catalyst 60, 60-112, 100, 100-112, 200, 200-212. Central names
  Catalyst 60, 100, and 200.
- DL4 MK2 (`0x00250000`). Central names DL4 MkII.
- Firehawk, Firehawk 1500, Firehawk Amp, Firehawk FX. Central names Firehawk
  1500 and Firehawk FX.
- Powercab, Powercab 112, 112 Plus, 212 Plus. Central names those three models.
- DT25 112, DT25 HD, DT50 112, DT50 212, DT50 Head.
- M5 (`0x000E0002`), M9 (`0x000E0001`), M13.
- FBV 2 MkII, FBV 3, FBV Express MkII, FBV MKIII, FBV Shortboard MkII.
- Pocket POD (`0x00000600`), Floor POD Plus (`0x00000500`), POD (`0x00000100`).
- Bass POD and Bass POD Pro, which are not the Bass PODxt rows.
- BackTrack and BackTrack + Mic. JM4. AX2. Duoverb. Echo Pro. Filter Pro.
  Mod Pro.
- Relay G10, G10R, G10S, G10T, G10TII, G30, G50, G70, G75, G90, and the
  matching receiver, transmitter, and bodypack rows, including the duplicate
  spellings. XD-V30, XD-V35, XD-V70, and XD-V75 bodypack, handheld, and
  receiver rows. Central names several Relay graphics. They were not opened.

## Pictures for #474

[#474](https://github.com/guirossibrum/VariaxWorkbench/issues/474) can copy
from these local files later. Nothing here is a license to commit the images.
The files below were opened and show the product named, except where a row
says the bytes are shared.

### Line 6 Central 1.06

Mac bundle resources, `Line 6 Central.app/Contents/Resources/` inside
`analysis/extracted/applications/central-1.06/macOS/`. A Windows duplicate of
these TIFFs was not compared.

| File | Opened picture |
| --- | --- |
| `UpdateGraphic_HelixFloor.tiff` (642,806 bytes) | Helix floorboard. The panel reads HELIX. |
| `UpdateGraphic_HelixLT.tiff` (648,152 bytes) | Helix LT floorboard. The panel reads HELIX LT. |
| `UpdateGraphic_HelixRack.tiff` (393,064 bytes) | Helix rack face. The panel reads HELIX. |
| `UpdateGraphic_PODHD500.tiff` (673,592 bytes) | POD HD500 floorboard. The panel reads POD HD500. |
| `UpdateGraphic_ProHD.tiff` (249,664 bytes) | Rack face whose left cheek reads POD HD and whose right cheek reads PRO X. The filename says ProHD. The opened picture is POD HD Pro X. |

Central has no second file, in the `UpdateGraphic_*` set, whose name is POD HD
Pro without X. A distinct picture of POD HD Pro, the non-X model, was not
found in this set.

### Line 6 Monkey 1.78

`analysis/extracted/applications/Line 6 Monkey/macOS/monkey-mac-app/Line 6 Monkey.app/Contents/Resources/`.
These PNG files are byte-identical to files in the Mac MIDI driver resources
at `analysis/extracted/drivers/Line 6/macOS/pod-drivers-mac-files/Line_6_Midi_Driver/Line6MIDI.plugin/Contents/Resources/`.
The driver copy is outside the five apps named for this search. It is listed
because the hash is how the Monkey file was identified.

| Monkey file | Same bytes | SHA-256 | Opened picture |
| --- | --- | --- | --- |
| `p18_1.png` | `HD500.png` | `1d1806e6404bf9d0a9276eba46c381c9619beeae34285c02c885c8503fd6c4b1` | POD HD500 floorboard. The panel reads PODHD500. |
| `p20_1.png` and `p26_1.png` | `HDPro.png` and `HDProX.png` | `ffcd1c4a2c69edeee36527718d2abbed78836bb312aa37e3a0ca5747b197e47d` | One image stored under all four names. The opened face reads POD HD PRO on the left and PRO X on the right. It is a POD HD Pro X picture, not a separate POD HD Pro picture. |

No Monkey filename contains Helix, and no Monkey PNG matched a Central Helix
TIFF. A Helix, Helix LT, or Helix Rack picture was not identified in Monkey.

Other Monkey files matched driver names and are not the six products: `p16_1`
is `HD300.png`, `p16_2` is `HD400.png`, `p19_1` is `HD.png` (same bytes as
`HDBean.png`), `p25_1` is `HD500X.png`. Those four were not opened. Their
subjects stay **unverified** beyond the filename and the hash.

### POD HD500X Edit 2.27

`HD500X-splash.png` was opened. It is the editor splash, titled POD HD500X
EDIT, with amp and cab controls. It is not a picture of POD HD500, POD HD
Pro, POD HD Pro X, Helix, Helix LT, or Helix Rack.

The user-manual title page was rendered. It is the same kind of editor
picture, titled POD HD500X EDIT. The manual's other embedded images were not
each opened. The text extract does not name Helix, Helix LT, Helix Rack, or
POD HD Pro X.

### Helix Stadium Native 1.4.1, Line 6 Updater 1.28, and the Workbench HD manual

Helix Stadium's extracted `res/images` names are amp, cabinet, and effect
graphics (`XY_BG_Amp_*`, `XY_CAB_*`, `XY-Delay-*`). None is named Helix
Floor, Helix LT, Helix Rack, POD HD500, POD HD Pro, or POD HD Pro X. Those
images were not each opened, so an unnamed product photo stays **unverified**.

Line 6 Updater has no PNG, JPEG, or TIFF in the local Updater trees that were
walked.

The Workbench HD 2.15 English manual, page 2, was rendered. It is a
screenshot of the guitar editor. It is not a picture of the six hosts. The
manual text names POD HD Pro, POD HD 500, POD X3 Live, POD X3 Pro, and Vetta
II as VDI hosts. It does not name Helix, POD HD500X, or POD HD Pro X. That
sentence is **static**. It is not a picture.

## Installers and firmware still to fetch

Nothing in this list was downloaded. "Not found" means the three search roots
above. A later public version of an app we already hold was not checked, so
these rows are the missing kinds, not a claim that the held version is the
final one.

Already local, and not proposed for fetch:

- Variax Workbench 1.75 Mac and Windows installers, and `Variax300_3.10.vxf`,
  `TylerVariax_2.23.vxf`
- Workbench HD 2.15 Mac and Windows installers
- Line 6 Edit 3.06.0 Mac and Windows installers, in Downloads
- GearBox 3.72 Mac and Windows installers, in Downloads
- POD HD500X Edit 2.27 Mac and Windows installers, and `P25-2.62.00.phf`
- PODxt `PODxt_3_01.xtf`, PODxt Live `PODxtLive_3_01.xtf` and PODxt Pro `PODxtPro_3_02.xtf`
- Spider V Remote 2.01 installers, and `SpiderV_30_60_2.05.0.svu`
- Central 1.06 (and the older 1.00 Windows installer), Monkey 1.78, Updater
  1.28, POD Farm 1.12 and 2.58, Helix Stadium Native 1.4.1
- Windows driver archive 4.2.7.7, which already contains separate driver
  folders for the POD HD models

Proposed for the owner to approve or reject:

1. HX Edit for Mac and Windows. Helix Floor, Helix LT, Helix Rack, and Helix
   Control have no local editor. The last version number is not known from a
   local file. Helix Stadium Native is not a substitute.
2. Helix, Helix LT, Helix Rack, and Helix Control firmware images. None found.
   HX Stomp, HX Stomp XL, HX Effects, HX One, POD GO, and POD GO Wireless
   firmware images were also not found. Their editor app is still unknown, so
   an editor fetch for those six waits until a local or published source names
   it.
3. Firmware images for POD HD500, POD HD Pro, POD HD Pro X, POD HD, POD HD300,
   and POD HD400. None found. A separate editor installer for the first three
   was not found, and no local file says that installer exists. This pass does
   not propose a guessed editor filename. An online check of whether one
   exists is a download and waits on approval.
4. POD X3, POD X3 Live, and POD X3 Pro firmware images. None found. GearBox
   itself is already local.
5. A standalone desktop PODxt firmware image for product `0x00030002`,
   and Bass PODxt, Bass PODxt Live, and Bass PODxt Pro firmware images.
6. A Variax 600 firmware image. The 300 and Tyler images are local. Variax
   500, 700, Acoustic, Bass, and Bass 705 images were not found. Their editor
   is still unknown, so an editor fetch waits with item 2's rule.
7. Flextone II, Flextone III, HD147, Vetta II Combo, Vetta II Head, POD 2.0,
   and POD Pro firmware images. None found. Line 6 Edit 3.06 is already local.

## Name-list aliases

`supported_devices.txt` has 44 names that are not row titles in
`supported-devices.txt`. They are spellings and family names of rows already
mapped, or bootloaders. They did not add an editor.

Examples: "Helix" beside the Helix rows; "POD HD 500", "Line 6 POD HD500X",
and "Line 6 POD HD Pro X"; "POD HD Bean", "POD HD500 SE", and "POD HD Pro SE";
"Bass POD XT" beside Bass PODxt; "HD 147"; "POD Go"; "Variax 300/600",
"Variax 500/700", and "Variax Tyler"; TonePort and GuitarPort spellings;
Catalyst and DL4 bootloader rows. The inventory file, the other way, has
Variax 300, 500, 600, and 700 as titles the name list folds into family lines.

## What this page does not claim

It does not claim that a held version is the last version Line 6 published.
It does not claim that POD HD500, POD HD Pro, and POD HD Pro X share POD
HD500X Edit 2.27's code. It does not claim a physical connection, a firmware
load, or a picture that was not opened. It does not copy installer or image
bytes into the repository.
