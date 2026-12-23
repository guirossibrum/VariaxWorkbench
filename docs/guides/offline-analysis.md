# Rebuild the offline Line 6 analysis

Work from the repository root. Use the [Line 6 download catalog](https://line6.com/software/)
to select the product, release and operating system. Put the unchanged archives
in `vendor/installers/`. The entries below identify the inspected downloads.
Availability of the exact legacy bytes is unverified unless the linked research
records a retrieval. If a release is missing from the catalog, reproduction
requires an existing lawful copy of the named archive. A matching display version
alone is insufficient. Compare the output of `sha256sum "vendor/installers/ARCHIVE"`
with the recorded digest before running a recipe.

## Source archives

The [artifact manifest](../../research/artifacts.json) gives the archive names
and SHA-256 for both Variax Workbench 1.75 installers, the macOS Audio-MIDI
7.6.8 and Windows 4.2.7.7 drivers, Variax 300/600 3.10 and PODxt Live 3.01.
The [Workbench HD package inventory](../research/line6-cross-product-evidence.md#artifact-identity-and-integrity)
pins Workbench HD 2.15 for Windows and macOS and the Windows Variax USB
Interface 1.0.7.2 driver. The [Spider V inventory](../research/spider-v30-inventory.md)
pins Remote 2.01 and Updater 1.28 for Windows and macOS, Windows Spider V
driver 2.00.0.0 and the Spider V30/60 2.05.0 SVU. Firmware archives are
device-specific and independent of the host OS.

| Product and version | Platform | Archive | SHA-256 |
| --- | --- | --- | --- |
| Line 6 Edit 3.06 | macOS | `Line 6 Edit 3.06.0.dmg` | `7a359d8c3c3c4ef9013a02ead7347cbe6fbfbf5ee52793df7ebee2dfa152c576` |
| Line 6 Edit 3.06 | Windows | `Line 6 Edit v3.06.0 Installer.exe` | `426ddbb1559f445bfc8d0c29c316c80fe19f9bf8ff2e71d61b065342783dbe24` |
| GearBox 3.72 | macOS | `GearBox 3.72.dmg` | `7086c5294965273d3386ea15299273a4b00b528cb6c39d15c630803b0acad0db` |
| GearBox 3.72 | Windows | `GearBox v3.72 Installer.exe` | `120e0a7cfe6e417bdd3de5a60c8c139dfb51067f6d519ed9ada2bc9015c921f0` |
| POD Farm 2.58 | macOS | `POD Farm 2.58.dmg` | `483e4129f2d319665ab7273194818acf570181cac8eb8f75dc5f96581715217e` |
| Variax 500/700 3.10 | Variax 500/700 | `Variax500_700_3.10.vxf` | `e44fe3eb6184b0e9d27b0cba7424e7549f2536a7e7b7196ce7f768a1079878a3` |
| Tyler Variax 2.23 | JTV | `TylerVariax_2.23.vxf` | `2fef487fa9e16ff0db123d8c7a53ffc8bfdcdf0cf7e100d20f91f305f10f01cf` |
| PODxt Pro 3.02 | PODxt Pro | `PODxtPro_3_02.xtf` | `4e9cfb9be7c0c5e9a49182111c1d261ee969a0e899f55e02fd45d4f2a51e8005` |
| POD X3 (HEAD `0x02000000`) | POD X3 | `tngbean.x3f` | `9b7dcb2c2561a36125a226d5c934ccbfe49c746dd982e0f38cc677427ac1d6c6` |
| POD X3 Live (HEAD `0x02010000`) | POD X3 Live | `tnglive.x3f` | `b884ec51b17adb9fa9eaa17cf54dc586daff788f7a8a6ecfa171607e0f12a2d4` |
| POD X3 1.21 | POD X3 | `tngbean_1.21.x3f` | `73be4a8d8889a535b8fb4177e3b2e8dacb88d3b472b43735bac21873102579b0` |
| POD X3 Pro 2.10 | POD X3 Pro | `tngRack_2.10.x3f` | `87ba3da5e38338e2804aed360b14f1385af7bb779e7da995fa17624a43507f1e` |

For paths inside the installers, see the [UI source register](../../assets/ui/SOURCES.md)
and [Workbench HD source register](../../assets/ui/workbench-hd/SOURCES.md).

## Tools and local directories

| Tool | Recorded version and role |
| --- | --- |
| [7-Zip](https://www.7-zip.org/download.html) | 26.06, `.tools/7zip/7zz`, for NSIS, ZIP, DMG partitions and HFS |
| [libarchive](https://www.libarchive.org/) | `bsdtar` for XAR and gzip/cpio payloads. Local 3.8.11 observed. The historical Spider extraction does not pin this version. |
| [CFR](https://www.benf.org/other/cfr/) | 0.152, `.tools/cfr-0.152.jar`, for Java class files |
| [Temurin](https://adoptium.net/temurin/releases/) | JDK 17.0.21 in the reference workflow. Ghidra's optional analysis profile uses JDK 25.0.5. |
| [Ghidra](https://github.com/NationalSecurityAgency/ghidra/releases) | 12.2, for native images and supported firmware architectures. The older REA bridge baseline used 12.1.4. |
| [Python](https://www.python.org/downloads/) | 3.11 minimum for setup, 3.14.8 reference baseline, 3.14.10 in the current local research environment |
| [Unicorn](https://www.unicorn-engine.org/) | 2.1.4 for offline CPU emulation, hash-locked by the Linux research profile |

Keep tools in `.tools/` and consult [tool pins](../../requirements-tools.json)
for provisioning. The repository does not distribute these tools. Use
`analysis/extracted/applications/<product>/<OS>/` for application payloads,
`analysis/extracted/drivers/<product>/<OS>/` for drivers and
`analysis/extracted/firmware/<device>/<version>/` for decoded regions.
Use the matching groups under `analysis/decompiled/` for CFR and Ghidra
projects. Keep reports in `analysis/reports/`, JTV analysis in
`analysis/jtv-506/` and `analysis/jtv-507/`, and original raster assets in
`assets/original-ui/`. Older helpers may use the exact paths listed in their
recipes. Use those paths when running the helpers.

## Applications and drivers

Extract every layer into a new empty destination under `analysis/extracted/`.
For Windows NSIS packages, set `archive` to the verified EXE and `out` to its
installer layer. List the package, then unpack it as data.

```sh
.tools/7zip/7zz l -slt "$archive"
.tools/7zip/7zz x -tNsis -aos "$archive" "-o$out"
```

For a macOS DMG, set `archive` to the verified DMG and `out` to its designated
analysis directory. From the first listing, select the HFS member and set
`hfs` to its extracted path. From the HFS layer, find the relevant flat
`.pkg` and set `pkg` to that path. Inspect the package listing before extracting.

```sh
.tools/7zip/7zz x '-t*' -aos "$archive" "-o$out/dmg"
.tools/7zip/7zz x -tHFS -aos "$hfs" "-o$out/volume"
mkdir "$out/pkg" "$out/payload"
bsdtar -tf "$pkg"
bsdtar -xf "$pkg" -C "$out/pkg" --no-same-owner --no-same-permissions
```

Set `payload` to the expanded package's `Payload` file. For a distribution
package with several components, unpack each component into its own empty
destination. For Workbench HD, the outer file is `Workbench HD.pkg` and the
editor component is `"$out/pkg/Workbench_HD.pkg/Payload"`.

```sh
bsdtar -tf "$payload"
bsdtar -xf "$payload" -C "$out/payload" --no-same-owner --no-same-permissions
```

The old Workbench package uses the version-specific
XAR and CPIO parser in [the pinned setup recipe](../research/reproducing-references.md#fresh-disposable-checkout).
Use that recipe for Workbench 1.75, including its embedded Windows ZIP. It
writes JAR, DLL and Mach-O inputs under `analysis/extracted/` and runs the
coefficient replay through `scripts/research_setup.py references`, with output
under `analysis/reports/reference-replay/`. The replay uses
[`coefficient_oracle.py`](../../scripts/coefficient_oracle.py) through its
reference drivers. The same guide lists each replay step.

For Java apps, set `jar` to the extracted JAR and `cfr_out` to a fresh path
under `analysis/decompiled/applications/<product>/<OS>/`.

```sh
.tools/jdk/bin/java -jar .tools/cfr-0.152.jar "$jar" --outputdir "$cfr_out"
```

For native apps and drivers, open an offline Ghidra project in the appropriate
`analysis/decompiled/` group. Import the extracted executable, DLL, SYS,
dylib or kext executable as data. Use the image header to choose the target.
Analyse each Mach-O architecture separately. For drivers, keep the INF,
CAT and package metadata for provenance. The driver research and coefficient
slice workflow describe what the maintainers inspected.
[Windows driver notes](../research/driver-windows-podxt.md)
· [Native analysis](../research/native-analysis.md)

The optional artwork catalog reads `analysis/extracted/windows-app/`
and writes `assets/original-ui/` and `analysis/ui-assets/index.html`. Use
an environment with Pillow and a fresh output directory.

```sh
python3 scripts/catalog_ui_assets.py
```

## Firmware and the JTV / Workbench HD walkthrough

Read firmware archives statically. Keep unfamiliar regions opaque. For
Variax 300/600 and PODxt Live, use the [firmware mapping recipe](../research/firmware-map.md).
For the original Java metadata comparison, the
[factory extraction guide](../research/factory-extraction.md) gives the
`DecodeFirmwareReference.java` classpath, compile command and private output
argument. For X3 and Spider V, follow their own
[container checks](../research/firmware-x3-dispatch.md) and
[archive inventory](../research/spider-v30-inventory.md). Do not reuse a map
across device families.

1. Extract both Workbench HD 2.15 packages using the Windows and macOS steps.
   On Windows, look for `Workbench HD/Workbench HD.exe` and the two asset files
   `FactoryPresets.bun` and `WB2Base.ast` in its `res/` directory. In the Mac
   payload, find `Workbench HD.app/Contents/MacOS/Workbench HD` and the asset
   files in `Workbench HD.app/Contents/Resources/`. Compare the files with
   the [program-math input table](../research/jtv-program-math.md).
   Import the executables as native images and use the
   [static loader notes](../research/workbench-hd-static-loader-evidence.md)
   to locate asset and preset handling. For UI resource bundles, set `bundle`
   to an extracted XGIM bundle and `art_out` to a fresh directory under
   `assets/original-ui/`. Run `python3 scripts/extract_xgim.py "$bundle" "$art_out"`
   to write the decoded images there.
2. Verify `TylerVariax_2.23.vxf` and replay the digest-bound reports. The
   [dispatch research](../research/firmware-jtv-dispatch.md) gives the commands
   for the decoder, handler, history, peer and factory cross-checks.
   To group the outputs by investigation, pass
   `--private-output analysis/jtv-506/disassembly` to
   `scripts/map_jtv_disassembly.py`. Save peer command output under
   `analysis/jtv-507/` if you need a local copy.
3. From the repository root, run the static checks below. Set `hd_win` to
   the extracted Windows app directory (`Workbench HD/`). The last check reads
   the installer-supplied asset files and compares generated metadata with the
   committed report. These commands require only the named Line 6 archives,
   the committed references and Python. They write no reports to disk.

```sh
jtv=vendor/installers/TylerVariax_2.23.vxf
python3 scripts/map_jtv_container.py "$jtv" --check research/jtv-223-container.json
python3 scripts/map_jtv_dispatch.py "$jtv" --check research/jtv-223-dispatch.json
python3 scripts/map_jtv_programs.py "$jtv" --check research/jtv-223-programs.json
python3 scripts/map_jtv_history.py "$jtv" --check research/jtv-223-opcode-history.json
python3 scripts/map_jtv_factory_crosscheck.py "$jtv" "$hd_win/res/FactoryPresets.bun" \
  --assets "$hd_win/res/WB2Base.ast" --check research/jtv-223-host-assets.json
```

### Historical emulation and host-math references

- **Handler emulation.** Export the CPU load image with
  `python3 scripts/export_jtv_handler_image.py "$jtv"`. Start with no existing
  image at the default destination, `analysis/jtv-506/jtv-223-image.bin` in the
  main checkout. Obtain the [upstream DSP56300 source](https://github.com/xemu-project/dsp56300/tree/aab3649fc452daf03da8b5e36fdc0c308d874101)
  at the exact revision in the [handler emulation recipe](../research/jtv-handler-emulation.md#reproduction).
  That recipe gives the tool directory, build and run commands, and the
  checked-in memory-switch patch required by the later fixture. New effects
  go to `analysis/jtv-506/runs/`. Old effects in `iter2/` and `iter4/` are
  records of past runs. The optional `host-render-43-program0` replay requires
  a pinned reference with no public regeneration recipe. It takes the exact
  private 1,092-word little-endian host-render seed via `JTV_HOST_PROGRAM`.
  Leave that variable unset to run the remaining transcript cases. [#506](https://github.com/guirossibrum/VariaxWorkbench/issues/506)
- **Program math.** The [program-math replay](../research/jtv-program-math.md#reproduction)
  requires a pinned reference with no public regeneration recipe. It takes the verified Line 6 inputs, Unicorn 2.1.4 and the exact `__TEXT` bytes
  of `/usr/lib/system/libsystem_m.dylib` from the macOS 27.2.1 build 26B131
  Rosetta cache subfile `dyld_shared_cache_x86_64.06`, at unslid address
  `0x7ffe1e566000`. The extracted bytes must hash to
  `782b42c65919bc3b3de7878ad50ba5ea4a718378ade8efabe93f3b19c2ed2b72`.
  If you have a lawfully obtained matching slice, keep it under
  `analysis/extracted/reference-data/`, pass it as `--apple-libm` in that
  recipe and keep the private words under `analysis/reports/504-jtv-math/`. [#504](https://github.com/guirossibrum/VariaxWorkbench/issues/504)

These two pinned private host-math references are inputs to the specific
historical runs above. The JTV firmware and Workbench HD editor walkthrough,
including the archive-only static checks, runs without them.

Use the resulting offline observations alongside the
[JTV capabilities](../reference/jtv-capabilities.md) and
[wire transactions](../reference/jtv-wire-transactions.md).

## Before committing

Add any new local output directory to [`.gitignore`](../../.gitignore) in
its own commit before putting files there. Follow the
[code guidelines](../../CODE_GUIDELINES.md#how-the-original-apps-were-studied).
Never run installers, load drivers, install firmware, run vendor apps against
devices, or bypass copy protection or licence checks. Keep results local.
Paraphrase findings in your own words and cite the original class and method
where known. Run `git status` before each commit and inspect the staged list.
The [offline check](../../scripts/check.sh) rejects tracked files in the
private analysis directories.
