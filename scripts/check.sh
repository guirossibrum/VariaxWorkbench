#!/usr/bin/env bash
# Offline lane checks; retain full output only in a temporary runtime file.
set -euo pipefail
repo=$(git rev-parse --show-toplevel)
export CARGO_INCREMENTAL=0
say() { printf 'cargo guard (VariaxWorkbench SSD rule): %s\n' "$*" >&2; }
if [[ -z ${CARGO_TARGET_DIR:-} ]]; then
    say "no build cache for $PWD. Lanes: work in your AC issue worktree. Others: set CARGO_TARGET_DIR to /home/grbrum/Documents/Code/VariaxWorkbench/target/shared-builds/<name>."
    exit 2
fi
t=$CARGO_TARGET_DIR
while [[ ! -e $t && $t != / ]]; do t=$(dirname -- "$t"); done
src=$(findmnt -no SOURCE -T "$t")
fs=$(findmnt -no FSTYPE -T "$t")
uuid=$(findmnt -no UUID -T "$t")
# Match the Storage SSD by filesystem UUID, not device name: NVMe kernel names
# (nvme0/nvme1) can swap across reboots, which would otherwise fool the guard.
case "$uuid/$fs" in
    7adcfd8a-c22c-4e08-8740-85800206dcb9/*|*/tmpfs) ;;
    *) say "refused: $CARGO_TARGET_DIR is on $src (not the Storage SSD). Use /home/grbrum/Documents/Code/VariaxWorkbench/target/shared-builds/<name> (Storage SSD) or tmpfs."; exit 2 ;;
esac
mode=${1:-}; shift || true
case "$mode" in
    quick|portable) (( $# > 0 )) || { echo "$mode requires at least one test filter" >&2; exit 2; } ;;
    full|windows|macos) (( $# == 0 )) || { echo "$mode takes no arguments" >&2; exit 2; } ;;
    *) echo 'Usage: scripts/check.sh {quick|portable} TEST_FILTER... | full | windows | macos' >&2; exit 2 ;;
esac
log=$(mktemp "${XDG_RUNTIME_DIR:-/tmp}/variax-check.XXXXXXXX")
trap 'rm -f -- "$log"' EXIT
step() {
    local name=$1; shift
    if "$@" >"$log" 2>&1; then
        printf '%s: pass\n' "$name"
        grep -E '^test result:' "$log" || true
    else
        printf '%s: FAIL\n' "$name" >&2
        grep -E '^    [^ ]|^test .* \.\.\. FAILED|^failures:' "$log" >&2 || true
        tail -40 "$log" >&2
        exit 1
    fi
}
check_private_paths() {
    local tracked
    tracked=$(git ls-files -- .tools/ vendor/ analysis/ assets/original-ui/ backups/) || return
    if [[ -n $tracked ]]; then
        printf 'Private analysis paths are tracked:\n%s\n' "$tracked" >&2
        return 1
    fi
}
cd "$repo"
step private-paths check_private_paths
step fmt cargo fmt --all -- --check
if [[ $mode == quick || $mode == portable ]]; then
    features=(--all-features)
    if [[ $mode == portable ]]; then
        features=(--no-default-features --features portable-math)
    fi
    for filter in "$@"; do step "test $filter" cargo test --offline --locked "${features[@]}" "$filter"; done
    exit
fi
if [[ $mode == macos ]]; then
    step macos-usb-build cargo build --offline --locked --target aarch64-apple-darwin \
        --no-default-features --features gui,pinned-math,usb \
        --bin variax-workbench-gui --bin variax-workbench
    exit
fi
if [[ $mode == windows ]]; then
    export CARGO_TARGET_X86_64_PC_WINDOWS_GNU_LINKER=x86_64-w64-mingw32-gcc
    export RUSTFLAGS='-C target-feature=+crt-static'
    target=(--offline --locked --target x86_64-pc-windows-gnu --no-default-features)
    offline_profile=(--features gui,portable-math)
    step windows-clippy cargo clippy "${target[@]}" "${offline_profile[@]}" --all-targets -- -D warnings
    step windows-usb-clippy cargo clippy "${target[@]}" --features gui,portable-math,usb --all-targets -- -D warnings
    step windows-build cargo build "${target[@]}" "${offline_profile[@]}" --release --bin variax-workbench-gui --bin variax-workbench
    exit
fi
step clippy cargo clippy --offline --all-features --all-targets -- -D warnings
step tests cargo test --offline --all-features
step gui env RUSTFLAGS='-D warnings' cargo check --offline --no-default-features --features gui --all-targets
cd "$repo/crates/line6-devices"
step line6-clippy cargo clippy --offline --all-features --all-targets -- -D warnings
step line6-tests cargo test --offline --all-features
cd "$repo/tools/variax-probe"
step probe-clippy cargo clippy --offline --all-features --all-targets -- -D warnings
step probe-tests cargo test --offline --all-features
