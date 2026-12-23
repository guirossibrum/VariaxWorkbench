# macOS package

The phase-one disk image places **Variax Workbench** and an
Applications shortcut in a Finder window. Drag Workbench onto Applications.
The disk image includes [How to open.txt](../../packaging/macos/How%20to%20open.txt)
for authorizing the first launch. Workbench uses an ad-hoc signature and ships
without notarization. The app icons and disk image background were created
for this package.

| Slice | Deployment target | Intended test machines |
| --- | --- | --- |
| Intel `x86_64` | macOS 10.15 | 2012 Intel iMac on Catalina 10.15.8 |
| Apple silicon `arm64` | macOS 11.0 | M1 Mac and Mac mini on current macOS |

Rust 1.99.1 accepts `MACOSX_DEPLOYMENT_TARGET=10.15` for Intel. On arm64
it raises that setting to 11.0, the earliest macOS release for Apple silicon.
The script sets each slice's effective target explicitly and checks the linked
binaries. [Rust Darwin targets](https://doc.rust-lang.org/rustc/platform-support/apple-darwin.html)

Workbench uses eframe's Glow/OpenGL renderer. Apple deprecated OpenGL
but ships it on Intel Catalina and Apple silicon. Glow uses the existing renderer
and avoids introducing wgpu's Metal backend and its separate adapter and
feature-level requirements on the 2012 iMac. Metal is the long-term API on
macOS. Linux retains its existing renderer selection. Launch and rendering on
the test Macs remain to be verified.
[Apple silicon porting guide](https://developer.apple.com/documentation/apple-silicon/porting-your-macos-apps-to-apple-silicon) ·
[eframe renderer features](https://github.com/emilk/egui/blob/0.33.3/crates/eframe/Cargo.toml)

## What is available

The offline Mac disk image includes offline editing and omits USB. The owner
USB image includes direct USB device actions. Mac file dialogs use macOS Standard Additions through
`osascript`, which avoids a dependency on save-panel APIs introduced after
Catalina. File types are checked when the app opens the selected path.

## Build on a Mac

Install Rust via rustup and Xcode Command Line Tools with a macOS SDK that
supports arm64 (SDK 11 or later). The tools provide Python 3.8 or newer.
Run this from the repository root:

```sh
packaging/macos/build.sh
```

Pass an output directory to use a location other than `dist/macos`. The
script downloads the Rust target libraries and Cargo dependencies as needed.
It uses hash-pinned wheels for the disk image's Finder layout. Those build
tools stay outside the apps. Each build puts its disk image and
`verification.txt` in a fresh output directory. The report records each
bundle's architecture, size and the raw `vtool -show-build` and `otool -L`
output for each slice. The build fails on an unexpected deployment target,
a non-system dylib, a broken signature or missing disk image contents.

Workbench loads its home screen and PODxt stage artwork from
`Variax Workbench.app/Contents/Resources/assets/ui`. The package includes a
`SHA256SUMS` file for those PNGs. The build checks each image against
[the approved artwork inventory](../../assets/ui/SOURCES.md) before signing
and verifies the manifest and every image again on the mounted disk image.
Workbench can load this artwork from Applications or another folder without
a source checkout.

## Release and owner USB packages

Use the [unified release command](../release-build.md) to build the official
offline set on native GitHub runners or the private Linux and macOS USB
pair. The hosted macOS job tests the offline profile, checks the disk image
and its bundles, and checks command-line startup on the runner's architecture.
Desktop launch, Finder layout and dialogs still need target-specific verification.
