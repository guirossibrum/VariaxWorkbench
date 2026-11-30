#!/usr/bin/env bash
# Runs inside the build sandbox against the staged source and Rust toolchain.
set -euo pipefail

: "${FLATPAK_DEST:?}" "${VARIAX_BUILD_NUMBER:?}" "${VARIAX_LOG_PROFILE:?}" "${RIG_CHECK_GIT_COMMIT:?}"
export RUSTC="$PWD/rust-toolchain/bin/rustc"
binaries=(variax-workbench-gui variax-workbench rig-check)
"$PWD/rust-toolchain/bin/cargo" build --offline --locked --release --no-default-features \
    --features gui,pinned-math,usb,rusb/vendored --bin "${binaries[0]}" --bin "${binaries[1]}" --bin "${binaries[2]}"

id=io.github.guirossibrum.VariaxWorkbench
libexec="$FLATPAK_DEST/libexec/variax-workbench"
for name in "${binaries[@]}"; do
    install -Dm755 "target/release/$name" "$libexec/$name"
    install -Dm755 packaging/flatpak/launch.sh "$FLATPAK_DEST/bin/$name"
done
"$libexec/variax-workbench" math-profile > "$libexec/math-profile.txt"
mkdir -p "$libexec/assets/ui"
cp -R assets/ui/{shell,pod-farm,SOURCES.md} "$libexec/assets/ui/"
install -Dm644 "packaging/flatpak/$id.desktop" "$FLATPAK_DEST/share/applications/$id.desktop"
install -Dm644 "packaging/linux/$id.svg" "$FLATPAK_DEST/share/icons/hicolor/scalable/apps/$id.svg"
install -Dm644 "packaging/linux/$id.xml" "$FLATPAK_DEST/share/mime/packages/$id.xml"
install -Dm644 packaging/flatpak/70-variax-workbench.rules \
    "$FLATPAK_DEST/share/variax-workbench/70-variax-workbench.rules"
