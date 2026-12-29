#!/bin/sh
# Native desktop + CLI by default. Pass --cli to omit the windowing stack.
set -eu
cd "$(dirname "$0")/.."
case "$*" in
    '') kind=desktop ;;
    --cli) kind=cli; set -- --no-default-features ;;
    *) echo "Usage: $0 [--cli]" >&2; exit 2 ;;
esac
os=$(uname -s)
case "$os" in Linux|Darwin) ;; *) echo "Use package-windows.ps1 on Windows" >&2; exit 1 ;; esac
cargo build --release --locked --workspace "$@"
version=$(awk -F '"' '/^version = /{print $2;exit}' Cargo.toml)
name="wormhole-rs-$version-$os-$(uname -m)-$kind"
mkdir -p dist
stage=$(mktemp -d "dist/build.XXXXXXXX")
trap 'rm -rf "$stage"' EXIT
root="$stage/$name"
mkdir -p "$root/bin"
cp README.md VALIDATION.md ../LICENSE "$root/"
cp "${CARGO_TARGET_DIR:-target}/release/wormhole-rs" "$root/bin/"
if [ "$os" = Linux ]; then
    cp packaging/install-linux.sh "$root/"
    if [ "$kind" = desktop ]; then
        cp packaging/org.soyrochus.WormholeRust.desktop "$root/"
    fi
elif [ "$kind" = desktop ]; then
    bundle="$root/Wormhole Rust.app/Contents"
    mkdir -p "$bundle/MacOS"
    sed "s/@VERSION@/$version/g" packaging/Info.plist >"$bundle/Info.plist"
    cp packaging/WormholeRust "$bundle/MacOS/"
    cp "$root/bin/wormhole-rs" "$bundle/MacOS/"
    plutil -lint "$bundle/Info.plist"
    hdiutil create -quiet -volname "Wormhole Rust" -srcfolder "$root" -format UDZO "$stage/$name.dmg"
    mv "$stage/$name.dmg" dist/
fi
tar -czf "$stage/$name.tar.gz" -C "$stage" "$name"
mv "$stage/$name.tar.gz" dist/
echo "dist/$name.tar.gz"
