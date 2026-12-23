# Build Workbench and Rig Check

For routine hardware testing, use the [local three-platform build](#owner-comparison-across-operating-systems).
GitHub Actions dispatch requires explicit owner authorization.

The Linux package includes the `variax-workbench` CLI next to the GUI and
Rig Check executables. The macOS package includes the universal CLI at
`Variax Workbench.app/Contents/MacOS/variax-workbench`. See the
[CLI user guide](reference/cli.md) for invocation.

## Authorized hosted release set

Run this from the repository with the GitHub CLI authenticated.

```sh
bash packaging/build-release.sh
```

The command fetches `origin/master` and resolves it to one full commit SHA.
GitHub Actions builds Workbench and Rig Check on native Linux, macOS and
Windows runners. Every worker checks out the pinned SHA. The release command
uses that commit's first-parent count as its build number, so rebuilding the
same revision on any platform gives the same number. A direct Cargo
development build displays `Build dev`. Older pinned revisions with the
original build-number file retain the number recorded at that commit.
The final job
recomputes the package checksums and verifies the source, build number, target and profile
in each worker's report. A missing, corrupt or mismatched package fails
the set. Workbench executables built by these workers carry their effective
minimum session-log level. The native workers check the shipped executable
with `--log-default-level`, which exits before starting logging, the GUI, or
device discovery. The macOS verifier also checks both architecture slices.
Public packages must report ERROR. Owner and development builds report TRACE. Each platform's verification report and
`release-manifest.json` entry record the observed `default_log_level`.
Use `--revision COMMIT` to select a master commit that includes the unified
build and its compiled log-level metadata.

The command waits for the exact run and returns its result. Open the run URL
it prints and download the
`release-set-<full SHA>` artifact after success. It contains the Linux
x64 tarball, universal macOS DMG and Windows x64 ZIP, verification reports
and a set manifest. Each package includes Workbench and Rig Check. The
Mac disk image carries both universal app bundles. The Linux archive omits
USB and uses pinned coefficient math because its Rig Check retains the PODxt
ALSA raw-MIDI route. The macOS and Windows offline packages use software-wide
math. [Packaged device routes](#packaged-device-routes)
An artifact-only run creates no GitHub release. For an authorized untested
alpha, append `--alpha-number N` with an unused positive number. All
three packages and the manifest are published under a single prerelease
tag after verification succeeds.

## Owner comparison across operating systems

Deliver Linux, macOS and Windows from one source revision and build number.
Run the owner build from Linux.

```sh
bash packaging/build-release.sh --owner-delivery
```

The command pins freshly fetched `origin/master` by default. Use
`--revision COMMIT` for an existing local revision without a fetch.
It builds Linux and universal macOS with the private USB worker and
cross-builds both Windows applications for `x86_64-pc-windows-gnu` on Linux.
The complete set appears in a new directory under `target/packages` after
all three packages pass the metadata and checksum checks. Keep only the latest
build; older versions can be rebuilt from their commit. Use `--output DIR`
to choose a different destination and `--mac-host HOST` to select the Mac
build and delivery host. Once the complete set is saved, the command copies
its verified DMG to that Mac's Downloads folder and prints the destination
and SHA-256. The filename includes the build number, short revision and
checksum prefix. An existing file with the matching checksum counts as
delivered, and a conflicting destination is preserved.

If delivery cannot be confirmed, the command exits with an error and prints
the retained set's path and a retry command. Retry from the saved set with
the same Mac host. The command rechecks all three packages against the saved
manifest and retries only the DMG transfer.

```sh
bash packaging/build-release.sh --retry-owner-dmg '/path/to/saved-owner-set' --mac-host HOST
```

In addition to the private USB build dependencies below, the Linux host
needs Rust stable with `x86_64-pc-windows-gnu` already installed, MinGW-w64
x64 GCC and binutils, and cached locked Cargo dependencies. The Windows
worker checks that stable and the project's pinned Rust 1.99.1 compiler
report the same compiler commit. It records the compiler used in the
manifest, the ZIP's `BUILD.txt`, and the verification report.

The Windows desktop apps use the Windows Direct3D 12 runtime and system FXC
shader compiler. DXGI can select the WARP software adapter when no compatible
hardware adapter is available. The ZIP contains no graphics runtime DLLs.
Use `scripts/check.sh windows` with the lane's Windows cache for the offline
Windows GNU release build and all-target Clippy checks for both the release
and USB feature profiles.

`release-manifest.json` records the SHA, build number, per-platform build
and math profiles, targets, checksums, and supported tests. Windows supports UI and file
operations and Rig Check Practice only. Its verification covers unsigned x64
PE files, Windows system imports, ZIP contents, and internal and detached
SHA-256 checksums. The manifest records the Linux cross-build origin and
marks native Windows smoke verification pending. Local owner delivery requires
TRACE on all three platforms. On Linux the Windows worker checks the compiled
level in the PE executable and the manifest verifier rechecks the ZIP payload
without running it. Linux and macOS use the USB profile and support approved live checks. Track Windows device
support under [#262](https://github.com/guirossibrum/VariaxWorkbench/issues/262)
and [#279](https://github.com/guirossibrum/VariaxWorkbench/issues/279).

With explicit Actions authorization, `--owner-delivery-hosted` uses the
artifact-only workflow's public Windows MSVC ZIP (ERROR) alongside the private
Linux and macOS packages (TRACE). It records the hosted artifact run ID and keeps
the DMG in the local set for manual transfer.

## Private owner USB build

Run this from Linux when only the private USB pair is needed.

```sh
bash packaging/build-release.sh --owner-usb
```

The Linux and macOS owner USB workers build with `gui,pinned-math,usb`.
Each verifies and records the compiled CLI's `pinned-glibc-corpus-v1`
math profile in `verification.txt`. The owner delivery manifest records
the same profile for both packages. The Windows offline package uses
`gui,portable-math` and the manifest records
`software-wide-v1/libm-0.2.16` from the verified Windows feature set.
[Coefficient math profiles and evidence](reference/math-profiles.md#owner-package-and-editor-profile-policy)

The private pair command checks each package's revision and hashes, puts the Linux executables and
local DMG under `target/packages`, and copies the verified DMG to the Mac's
Downloads folder. Both packages record one source SHA and build number and
use the local Linux and Mac build hosts. Windows USB is pending. `--revision COMMIT`,
`--mac-host HOST`, and `--output DIR` select the revision, SSH host and
local evidence directory. For a revision predating the pinned-math package
switch, use the release tooling from that revision. Saved deliveries can
still use the current DMG retry command.

The Linux host needs Rust 1.99.1, cached locked Cargo dependencies, OpenSSH
and `flock`. The Mac needs working SSH access and Xcode command-line tools.
The private build uses the established temporary Mac toolchain and DMG
build dependencies. The command prepares packages for hardware testing.


## Packaged device routes

| Build | Shipped entry points | Coefficient profile and device routes |
| --- | --- | --- |
| Linux owner USB | Workbench GUI, Workbench CLI, Rig Check | `pinned-glibc-corpus-v1`. Native Variax USB relay and PODxt routes are compiled. |
| macOS owner USB (arm64 and x86-64) | Workbench GUI, Workbench CLI, Rig Check | `pinned-glibc-corpus-v1`. Native direct USB routes for both roles are compiled. |
| Linux Flatpak (`public` and `owner`) | Workbench GUI, Workbench CLI, Rig Check | `pinned-glibc-corpus-v1`. USB is compiled. Runtime device access depends on the sandbox and host permissions below. |
| Hosted Linux archive (`offline` worker) | Workbench GUI, Workbench CLI, Rig Check | `pinned-glibc-corpus-v1`. USB is omitted. Rig Check can open PODxt ALSA raw MIDI. |
| Standalone Linux Rig Check folder | Rig Check | `host-std-v1` from the Cargo defaults. Native Linux device routes are compiled. |
| macOS offline DMG (arm64 and x86-64) | Workbench GUI, Workbench CLI, Rig Check | `software-wide-v1/libm-0.2.16`. No native device route is compiled. |
| Windows offline ZIP (GNU and MSVC) | Workbench GUI, Rig Check, bundled Zadig 2.9 | `software-wide-v1/libm-0.2.16`. No native device route is compiled and the Workbench CLI is absent. |

The Windows ZIP carries Zadig 2.9 from libwdi v1.5.1 unchanged, with its
GPLv3 license and a source link, under `zadig/` (#646). The package script
downloads each pinned file once into `target/shared-builds/zadig/` and checks
its SHA-256 there and again in the ZIP; a changed byte stops the build.

Ordinary Linux and macOS Cargo defaults build the GUI, CLI and Rig Check with
`gui,usb` and `host-std-v1`. The unified command supersedes the historical
`scripts/package_linux.py` archive recipe, whose original hardware-lock
preflight prevents it from building on current source.

## Local Linux Flatpak

The x86-64 Flatpak contains Variax Workbench, its CLI, and Rig Check.
The app ID is `io.github.guirossibrum.VariaxWorkbench`. Build it on x86-64
Linux with the following inputs already installed.

- Host packages `flatpak` 1.16.0 or later and `flatpak-builder`. The worker
  also uses Python 3.11 or later, Git, tar, and rustup.
- Flatpak refs `org.freedesktop.Platform/x86_64/25.08` and
  `org.freedesktop.Sdk/x86_64/25.08`. Provision both from your approved local
  source before building. The package command checks the installed refs and
  records their OSTree commits.
- Rust `1.99.1-x86_64-unknown-linux-gnu` and the complete locked Cargo crate
  cache. The pinned Linux Rust toolchain is staged as a local build input.
  The SDK Rust extension is unnecessary.

```sh
bash packaging/build-release.sh --flatpak --revision COMMIT --output ./target/packages
bash packaging/build-release.sh --flatpak --flatpak-profile owner --revision COMMIT
```

The default revision is the existing local `origin/master`. The command
archives only the pinned Git tree, vendors its locked crates from the local
cache, and builds in the SDK with Cargo offline and Flatpak Builder downloads
and updates disabled. The bundle export uses the source commit time. For
reproduction, use the same Git revision, recorded SDK and platform commits,
Rust compiler, and packaging tools. The public profile compiles ERROR
logging and the owner profile compiles TRACE. Both use
`gui,pinned-math,usb,rusb/vendored` for Workbench, its CLI, and Rig Check.
During staging, the compiled CLI reports `pinned-glibc-corpus-v1`. The
builder verifies that result and records it in `verification.txt` and
`release-manifest.json`. The output directory contains the bundle, generated build manifest, effective
Flatpak metadata, udev rule, revision and build-number files, verification
report, release manifest, and detached SHA-256 list.

### Install the local bundle

From the build output directory, verify and install the bundle with the
25.08 Platform already available locally.

```sh
sha256sum -c SHA256SUMS
flatpak install --user --bundle --no-deps --no-related ./io.github.guirossibrum.VariaxWorkbench.flatpak
```

In your active desktop session, create the two shared rig lock files before
starting any Flatpak entry point. They live in the session runtime directory,
so repeat this after a new login if the files are absent.

```sh
: "${XDG_RUNTIME_DIR:?Sign in to your desktop session first}"
touch -h -- "$XDG_RUNTIME_DIR/variax-workbench-podxt-live.lock"     "$XDG_RUNTIME_DIR/variax-workbench-podxt-live.active.lock"
```

The sandbox bind-mounts both files read-only and all three launchers check
for them. Linux flock on those shared files coordinates the Flatpak with
native Workbench and Rig Check under the same user and desktop session.
Keep the files in place during that session.

For hardware access, install the shipped rule on the **host**, reload the rules,
then reconnect the PODxt Live. Its `uaccess` tag grants the active local seat
user access to USB device `0e41:4650`, which includes the Variax relay.

```sh
sudo install -m 0644 70-variax-workbench.rules /etc/udev/rules.d/70-variax-workbench.rules
sudo udevadm control --reload-rules
```

Start Workbench from the launcher or run one of the packaged entry points.

```sh
flatpak run io.github.guirossibrum.VariaxWorkbench
flatpak run --command=variax-workbench io.github.guirossibrum.VariaxWorkbench --help
flatpak run --command=rig-check io.github.guirossibrum.VariaxWorkbench --help
```

The sandbox's `XDG_DATA_HOME` is normally
`~/.var/app/io.github.guirossibrum.VariaxWorkbench/data` on the host.
Workbench stores preferences, library selections and managed caches under
its `variax-workbench` subdirectory. The Flatpak grants write access to
`Documents/Rig Check/` for new backups, logs and reports. Use the desktop
file chooser to grant access to other destinations. Older logs remain under
the sandbox's data directory.

### Sandbox access and hardware testing

`--device=usb` exposes the USB bus nodes to direct libusb calls. Host udev
permissions still apply. Flatpak 1.16 supports this narrower grant.
The VID/PID queries in `--usb` apply to USB portal clients. Workbench opens
usbfs directly and uses the host udev rule to target the supported device.
`--device=dri` enables graphics acceleration. Wayland and fallback X11 provide
the display connection, with shared IPC for X11. The only explicit host file
grants are the two rig lock files.

The checked Linux Variax relay path claims and releases its interface through
the device file descriptor. The vendored libusb backend uses usbfs ioctls on
that descriptor for kernel driver detach and reattach. Initial libusb discovery also needs visibility into the sandbox's USB and sysfs
views. The route relies on the host driver, node permissions, and kernel and
sandbox ioctl behavior.
The hardware test must confirm claim and checked release with
`snd-usb-variax` bound on the host.

The Linux PODxt ALSA raw-MIDI path also needs `/dev/snd`. The USB grant covers
the direct USB route. Raw MIDI requires the wider `--device=all` override
for a separate hardware test, or the native Linux package. Host
inventory and other sandboxed routes remain untested on hardware.

Local owner builds reuse `target/shared-builds/release` for Linux compilation
and use `target/shared-builds/release-stage` for disposable inputs;
pass `--work-dir DIR` to choose another Storage SSD or tmpfs location. The
work directory must not exist and is removed when the build ends.
The output directory receives the verified packages.
