#!/bin/sh
set -eu

# The host and all sandboxed entry points must open the same rig lock files.
case "${XDG_RUNTIME_DIR:-}" in
    /*) ;;
    *) printf '%s\n' 'Sign in to a desktop session with XDG_RUNTIME_DIR set.' >&2; exit 1 ;;
esac
for name in variax-workbench-podxt-live.lock variax-workbench-podxt-live.active.lock; do
    path="$XDG_RUNTIME_DIR/$name"
    if [ ! -f "$path" ] || [ -L "$path" ]; then
        printf '%s\n' 'Set up the shared host rig locks before starting the Flatpak. See the Flatpak section in docs/release-build.md.' >&2
        exit 1
    fi
done

unset VARIAX_WORKBENCH_DATA_DIR
exec "/app/libexec/variax-workbench/${0##*/}" "$@"
