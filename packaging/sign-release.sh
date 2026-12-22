#!/bin/bash
# Run only on a disposable macOS runner, with a protected GitHub environment.
set -euo pipefail
umask 077
cd "$(dirname "$0")/.."

: "${APPLE_CERTIFICATE:?Missing Base64 Developer ID Application P12}"
: "${APPLE_CERTIFICATE_PASSWORD:?Missing P12 export password}"
: "${APPLE_TEAM_ID:?Missing Apple developer team ID}"
: "${APPLE_ID:?Missing Apple Account email}"
: "${APPLE_PASSWORD:?Missing app-specific password}"
[[ "${RUNNER_OS:-}" == macOS && "${GITHUB_REF:-}" == refs/heads/main ]] || exit 1

app=target/release/bundle/macos/Tamp.app
dmg=target/release/bundle/dmg/Tamp-arm64.dmg
work=$(mktemp -d "${RUNNER_TEMP:?}/tamp.XXXXXX")
keychain="$work/signing.keychain-db"
# codesign looks up the private key through the user search list. Preserve the
# runner's existing keychains, including entries whose paths contain spaces.
original=()
while IFS= read -r path; do
  original+=("$path")
done < <(security list-keychains -d user | sed -E 's/^[[:space:]]*"//;s/"[[:space:]]*$//')
cleanup() {
  if (( ${#original[@]} )); then
    security list-keychains -d user -s "${original[@]}" || true
  fi
  security delete-keychain "$keychain" >/dev/null 2>&1 || true
  rm -rf "$work"
}
trap cleanup EXIT

password=$(openssl rand -hex 32)
security create-keychain -p "$password" "$keychain"
security set-keychain-settings -lut 3600 "$keychain"
security unlock-keychain -p "$password" "$keychain"
security list-keychains -d user -s "$keychain" ${original[@]+"${original[@]}"}
printf '%s' "$APPLE_CERTIFICATE" | base64 -D > "$work/signing.p12"
unset APPLE_CERTIFICATE
security import "$work/signing.p12" -k "$keychain" -P "$APPLE_CERTIFICATE_PASSWORD" -T /usr/bin/codesign
rm "$work/signing.p12"
unset APPLE_CERTIFICATE_PASSWORD
security set-key-partition-list -S apple-tool:,apple:,codesign: -s -k "$password" "$keychain" >/dev/null

identity=$(security find-identity -v -p codesigning "$keychain" |
  awk -v team="$APPLE_TEAM_ID" '/"Developer ID Application: / && index($0, "(" team ")") { print $2 }')
if ! [[ "$identity" =~ ^[[:xdigit:]]{40}$ ]]; then
  echo "Expected exactly one Developer ID Application identity for the configured team." >&2
  exit 1
fi
echo "Checking Developer ID visibility in the signing search list"
security find-identity -v -p codesigning | grep -F "$identity" >/dev/null || {
  echo "Imported identity is missing from the user keychain search list." >&2
  exit 1
}
echo "Validating notarization credentials"
xcrun notarytool store-credentials Tamp --keychain "$keychain" \
  --apple-id "$APPLE_ID" --password "$APPLE_PASSWORD" --team-id "$APPLE_TEAM_ID"
unset APPLE_ID APPLE_PASSWORD

if [[ "${1:-}" == --check-only ]]; then
  bash packaging/check-signing.sh "$identity"
  exit 0
fi

echo "Signing the app with Developer ID"
codesign --force --sign "$identity" --options runtime --timestamp "$app"
bash packaging/package.sh
echo "Signing the installer with Developer ID"
codesign --sign "$identity" --timestamp "$dmg"
echo "Submitting the signed installer for notarization"
xcrun notarytool submit "$dmg" --keychain "$keychain" --keychain-profile Tamp \
  --wait --timeout 30m --output-format json > "$work/result.json"
status=$(plutil -extract status raw "$work/result.json")
if [[ "$status" != Accepted ]]; then
  echo "Apple notarization status: $status. Submission ID: $(plutil -extract id raw "$work/result.json")" >&2
  exit 1
fi
xcrun stapler staple "$dmg"
xcrun stapler validate "$dmg"
codesign --verify --strict --verbose=2 "$dmg"
spctl --assess --type open --context context:primary-signature --verbose=2 "$dmg"
# Signing and stapling both change the bytes shipped to users.
(cd "$(dirname "$dmg")" && shasum -a 256 Tamp-arm64.dmg > Tamp-arm64.dmg.sha256)
