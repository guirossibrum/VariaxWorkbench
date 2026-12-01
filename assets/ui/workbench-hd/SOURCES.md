# Workbench HD device artwork

These are the splash and Home card icons for the Workbench HD devices in
[#474](https://github.com/guirossibrum/VariaxWorkbench/issues/474). The Home
card reserves a 64×64 icon (`START_ICON` in `src/app/shell/mod.rs`). The
device list paints the same artwork in a 48×48 slot. Every file here is a
64×64 RGBA PNG. `assets::paint` keeps the picture's aspect inside that slot.

Workbench HD 2.15 has no image file named for these devices. The ten files
come from the other local Line 6 apps. Seven Monkey icons were already
64×64 and are copied byte for byte, so the two checksums match. The three
Helix pictures exist only as large Central TIFFs. Each was converted to
RGBA, cropped to its opaque bounds, scaled with a Lanczos filter so the
longer side is 64 pixels, and centered on a transparent 64×64 canvas.

Line 6 Central 1.06 has no installer under `vendor/installers`. The held
archive is the local Mac package
`analysis/extracted/applications/central-1.06/macOS/central-1.06-mac/Line 6 Central Installer/Line 6 Central.pkg`
(68,151,143 bytes, SHA-256
`8b8c7c7ac7850251b12d0710f30d8f557dbb73ffc429d3b0200649cdfd2e3b54`).
Resource paths below are inside the unpacked `Line 6 Central.app`.
`Line6CentralInstaller1.00.exe` is a different version and is not the
source of these files.

Line 6 Monkey 1.78 is `vendor/installers/Line 6 Monkey 1.78.dmg`
(3,792,653 bytes, SHA-256
`96dbb7f11635a736a84def227a76dd99aa8028cff4d01f047774e2d1f3b3b3a0`),
the same bytes as `vendor/installers/Line6-Monkey-1.78.dmg`. Resource
paths below are inside `Line 6 Monkey.app` from
`analysis/extracted/applications/Line 6 Monkey/macOS/monkey-mac-app/`.

Four Monkey files match Mac MIDI driver resources of the same hash, under
`analysis/extracted/drivers/Line 6/macOS/pod-drivers-mac-files/Line_6_Midi_Driver/Line6MIDI.plugin/Contents/Resources/`.
The driver is not the source. Those names are how the Monkey files were
identified:

| Monkey file | Same bytes |
| --- | --- |
| `p18_1.png` | `HD500.png` |
| `p20_1.png` | `p26_1.png`, `HDPro.png`, and `HDProX.png` |
| `p25_1.png` | `HD500X.png` |

| File | Device | Product | Version | Archive path | Source SHA-256 | Repackaged SHA-256 |
| --- | --- | --- | --- | --- | --- | --- |
| `helix.png` | Helix | Line 6 Central | 1.06 | `Line 6 Central.app/Contents/Resources/UpdateGraphic_HelixFloor.tiff`, 532×284, opaque bounds (10, 0, 507, 284), fitted content 64×37 | `712e4c7114007f469ead920388ae55cf52baeb65aac2f272fa97d41e588baf0a` | `4a264b06e8e4f7a1d08534ab98a873bcf960d7d2c53c43e3050626ec8fa9d141` |
| `helix-lt.png` | Helix LT | Line 6 Central | 1.06 | `Line 6 Central.app/Contents/Resources/UpdateGraphic_HelixLT.tiff`, 250×132, fitted content 64×34 | `820f2722aeb167ce0a428d7e94c865c57db2223d19074b47497224d6837f30a6` | `33f7cfb8e1e7f4a5f3dcd0fa343f7ea94602436dcd6c586226ee795b18416465` |
| `helix-rack.png` | Helix Rack | Line 6 Central | 1.06 | `Line 6 Central.app/Contents/Resources/UpdateGraphic_HelixRack.tiff`, 500×137, fitted content 64×18 | `4427511d9008cde73afbc563eed395a0a23103728f97323a2a805ea9a5185b1d` | `a9f8e50a0439612b64eb94dc4bd5a5ebc0be6cfb8d9c7525360a060cf160f91a` |
| `james-tyler-variax.png` | James Tyler Variax | Line 6 Monkey | 1.78 | `Line 6 Monkey.app/Contents/Resources/g11_1.png`, 64×64 | `9731e76f312b090c314ff8bf15b0227f3f3fadba4a637a1b000d0610957887bd` | `9731e76f312b090c314ff8bf15b0227f3f3fadba4a637a1b000d0610957887bd` |
| `pod-hd-pro-x.png` | POD HD Pro X | Line 6 Monkey | 1.78 | `Line 6 Monkey.app/Contents/Resources/p20_1.png`, 64×64 | `ffcd1c4a2c69edeee36527718d2abbed78836bb312aa37e3a0ca5747b197e47d` | `ffcd1c4a2c69edeee36527718d2abbed78836bb312aa37e3a0ca5747b197e47d` |
| `pod-hd500.png` | POD HD500 | Line 6 Monkey | 1.78 | `Line 6 Monkey.app/Contents/Resources/p18_1.png`, 64×64 | `1d1806e6404bf9d0a9276eba46c381c9619beeae34285c02c885c8503fd6c4b1` | `1d1806e6404bf9d0a9276eba46c381c9619beeae34285c02c885c8503fd6c4b1` |
| `pod-hd500x.png` | POD HD500X | Line 6 Monkey | 1.78 | `Line 6 Monkey.app/Contents/Resources/p25_1.png`, 64×64 | `356918608abb57774be598dfa4e155000b3e513956db5d28fe6a711606a182a0` | `356918608abb57774be598dfa4e155000b3e513956db5d28fe6a711606a182a0` |
| `variax-shuriken.png` | Variax Shuriken | Line 6 Monkey | 1.78 | `Line 6 Monkey.app/Contents/Resources/g11_Shuriken.png`, 64×64 | `27701a4291ee125e2ca35673bb4ef828bc1c7129d885a1891a27fa659d6bef32` | `27701a4291ee125e2ca35673bb4ef828bc1c7129d885a1891a27fa659d6bef32` |
| `variax-standard.png` | Variax Standard | Line 6 Monkey | 1.78 | `Line 6 Monkey.app/Contents/Resources/g11_1std.png`, 64×64 | `bbf68ed5d645ea362525d77ba48898fd522d2db73426af89117b768df5b394de` | `bbf68ed5d645ea362525d77ba48898fd522d2db73426af89117b768df5b394de` |
| `variax-usb-interface.png` | Variax USB Interface | Line 6 Monkey | 1.78 | `Line 6 Monkey.app/Contents/Resources/seamonkey.png`, 64×64 | `a1817c923f47fae136014a198f842d56c09addb9658474eba4452975711230fb` | `a1817c923f47fae136014a198f842d56c09addb9658474eba4452975711230fb` |

The opened Central Helix TIFFs show a Helix floorboard, a Helix LT
floorboard, and a Helix rack face. The POD HD500 icon is the Monkey file
that matches driver `HD500.png`. The POD HD Pro X icon is the Monkey file
that matches driver `HDProX.png`; the opened face reads POD HD on the left
and PRO X on the right. Central `UpdateGraphic_ProHD.tiff` (780×186,
249,664 bytes) is that same subject and is not included, because the card
uses the 64×64 icon.

These bindings are filename or name inferences:

- James Tyler Variax is `g11_1.png`, three guitars side by side. Which body
  is JTV-59, JTV-69, JTV-89, or JTV-89F is unverified. The file is not split.
- Variax Standard is `g11_1std.png`, one guitar with a white pickguard.
- Variax Shuriken is `g11_Shuriken.png`, one double-cutaway guitar. It does
  not split SR270 from SR250.
- Variax USB Interface is `seamonkey.png`, a small grey box. MIDI id
  `0x700001` is named SeaMonkey. The PNG is not labeled with VID `0x0E41`
  or PID `0x534D`.
- POD HD500X is `p25_1.png`, the same bytes as driver `HD500X.png`. The
  panel text is not legible at 64 pixels. The bytes differ from the POD
  HD500 icon. The name is the filename.

## POD HD Pro

POD HD Pro has no file in this directory. No separate picture of the non-X
POD HD Pro was found. The opened Pro pictures are the POD HD Pro X face
above. The owner has not decided between reusing that picture and a drawn
picture.

## Pictures left in the local archives

Workbench HD's `guitar-01.png` through `guitar-24.png`, and its 91-image
artwork export, stay in the local extraction. Binding those renders to body
names is unverified, and they are not the splash or Home card size. Also
left local: the Helix Control TIFF, the POD HD500X editor splash, Monkey
`variax.png`, and Central `UpdateGraphic_PODHD500.tiff`.
