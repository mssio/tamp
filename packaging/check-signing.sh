#!/bin/bash
# Exercise the release signing flags without building Tamp or publishing anything.
set -euo pipefail
identity=${1:?Pass the SHA-1 fingerprint of a Developer ID Application identity}
[[ "$identity" =~ ^[[:xdigit:]]{40}$ ]] || exit 1
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
app="$work/TampSigningCheck.app"
mkdir -p "$app/Contents/MacOS"
cat > "$app/Contents/Info.plist" <<'PLIST'
<plist version="1.0"><dict>
  <key>CFBundleIdentifier</key><string>io.mss.tamp.signing-check</string>
  <key>CFBundleExecutable</key><string>check</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleVersion</key><string>1</string>
</dict></plist>
PLIST
printf 'int main(void) { return 0; }\n' | xcrun clang -arch arm64 -x c - -o "$app/Contents/MacOS/check"
codesign --force --sign "$identity" --options runtime --timestamp "$app"
codesign --verify --deep --strict -R='anchor apple generic and certificate leaf[field.1.2.840.113635.100.6.1.13] exists' "$app"
lipo "$app/Contents/MacOS/check" -verify_arch arm64
echo "Developer ID signing and ARM64 verification passed."
