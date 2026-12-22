#!/bin/bash
# Package an existing release bundle. No Finder or interactive login required.
set -euo pipefail
cd "$(dirname "$0")/.."
app=target/release/bundle/macos/Tamp.app
test "$(plutil -extract CFBundleName raw "$app/Contents/Info.plist")" = Tamp
codesign --verify --deep --strict "$app"
# Xcode 16 treats every argument after -verify_arch as an architecture.
lipo "$app/Contents/MacOS/tamp" -verify_arch arm64

swift packaging/background.swift target
mkdir -p target/release/bundle/dmg
out=target/release/bundle/dmg/Tamp-arm64.dmg
stage=$(mktemp -d target/release/bundle/dmg/staging.XXXXXX)
mount="$PWD/$stage/mounted"
mkdir "$mount"
mounted=false
cleanup() {
    if "$mounted"; then
        hdiutil detach "$mount" || return 1
    fi
    rm -rf "$stage"
}
trap cleanup EXIT
dmgbuild -s packaging/dmg.py "Tamp" "$stage/Tamp.dmg"
hdiutil verify "$stage/Tamp.dmg"
hdiutil attach -readonly -nobrowse -mountpoint "$mount" "$stage/Tamp.dmg"
mounted=true
codesign --verify --deep --strict "$mount/Tamp.app"
test "$(readlink "$mount/Applications")" = /Applications
test -s "$mount/.DS_Store"
cmp "$mount/.VolumeIcon.icns" "$mount/Tamp.app/Contents/Resources/icon.icns"
hdiutil detach "$mount"
mounted=false
mv "$stage/Tamp.dmg" "$out"
(cd "$(dirname "$out")" && shasum -a 256 Tamp-arm64.dmg > Tamp-arm64.dmg.sha256)
echo "$out"
