#!/bin/bash
# Keep all credentials in the user's login keychain. Use a Developer ID
# Application identity for the app, its extensions and the outer disk image.
set -euo pipefail
cd "$(dirname "$0")/.."
team=$(printf '%s' "${1:-}")
profile=${2:-notepadrr}
if [[ ! "$team" =~ ^[A-Z0-9]{10}$ || $# -gt 2 ]]; then
    echo "Usage: scripts/notarize.sh TEAM_ID [KEYCHAIN_PROFILE]" >&2
    exit 2
fi
identities=$(security find-identity -v -p codesigning | awk -v team="$team" \
    'index($0, "\"Developer ID Application: ") && index($0, "(" team ")\"") { print $2 }')
if [[ ! "$identities" =~ ^[A-Fa-f0-9]{40}$ ]]; then
    echo "Expected exactly one valid Developer ID Application identity for $team in Keychain." >&2
    exit 1
fi
if ! xcrun notarytool history --keychain-profile "$profile" >/dev/null; then
    if [[ ! -t 0 ]]; then exit 1; fi
    echo "Cannot access profile '$profile'. Press Return to stop, or enter your Apple Account email to configure this profile."
    read -r -p "Apple Account email: " account
    [[ -n "$account" ]] || exit 1
    # notarytool itself prompts for an app-specific password without echo.
    xcrun notarytool store-credentials "$profile" --apple-id "$account" --team-id "$team"
fi
scripts/package-dmg.sh --developer-id "$identities" "$team"
name=$(cat PRODUCT_NAME)
info="dist/gpui/$name.app/Contents/Info.plist"
version=$(plutil -extract CFBundleShortVersionString raw "$info")
build=$(plutil -extract CFBundleVersion raw "$info")
base="$name-$version-$build-arm64"
signed="dist/$base-signed.dmg"
final="dist/$base-notarized.dmg"
mkdir -p target/notary
receipt=$(mktemp "$PWD/target/notary/submission.XXXXXX")
echo "Submitting $signed to Apple. Receipt: $receipt"
xcrun notarytool submit "$signed" --keychain-profile "$profile" --output-format json > "$receipt"
submission=$(plutil -extract id raw "$receipt")
echo "Submission ID: $submission"
xcrun notarytool wait "$submission" --keychain-profile "$profile" || \
    echo "Checking the submission status directly…" >&2
xcrun notarytool info "$submission" --keychain-profile "$profile" --output-format json > "$receipt.status"
status=$(plutil -extract status raw "$receipt.status")
if [[ "$status" != Accepted ]]; then
    echo "Apple returned: $status. No ticket attached." >&2
    xcrun notarytool log "$submission" --keychain-profile "$profile" || true
    exit 1
fi
work=$(mktemp -d "$PWD/target/notary/staple.XXXXXX")
trap 'rm -rf "$work"' EXIT
cp "$signed" "$work/release.dmg"
xcrun stapler staple "$work/release.dmg"
xcrun stapler validate "$work/release.dmg"
codesign --verify --strict "$work/release.dmg"
hdiutil verify "$work/release.dmg"
spctl --assess --type open --context context:primary-signature --verbose=2 "$work/release.dmg"
mv "$work/release.dmg" "$final"
(cd dist && shasum -a 256 "$base-notarized.dmg" > "$base-notarized.dmg.sha256")
echo "Notarized and verified: $final"
