#!/bin/sh
# Run from the extracted archive. Never touch the Python application's files.
set -eu
cd "$(dirname "$0")"
prefix=${PREFIX:-"$HOME/.local"}
desktop=org.soyrochus.WormholeRust.desktop
shortcut="$prefix/share/applications/$desktop"
binary="$prefix/bin/wormhole-rs"
case "$prefix" in
    /*) ;;
    *) echo "PREFIX must be absolute" >&2; exit 1 ;;
esac
case "$prefix" in
    *[!A-Za-z0-9_./\ -]*) echo "Use a simple installation path" >&2; exit 1 ;;
esac
case "$*" in
    --uninstall)
        rm -f -- "$binary" "$shortcut"
        echo "Removed Wormhole Rust from $prefix"
        exit 0 ;;
    '') ;;
    *) echo "Usage: $0 [--uninstall]" >&2; exit 2 ;;
esac
test -x bin/wormhole-rs || { echo "Run the installer from a release archive" >&2; exit 1; }
install -Dm755 bin/wormhole-rs "$binary"
if [ -f "$desktop" ]; then
    mkdir -p "$(dirname "$shortcut")"
    temp=$(mktemp "$prefix/share/applications/.wormhole-rs.XXXXXXXX")
    trap 'rm -f -- "$temp"' EXIT
    sed "s|^Exec=.*|Exec=\"$binary\" --gui|" "$desktop" >"$temp"
    chmod 644 "$temp"
    mv -f "$temp" "$shortcut"
else
    rm -f -- "$shortcut"
fi
"$binary" --version
echo "Installed $binary"
