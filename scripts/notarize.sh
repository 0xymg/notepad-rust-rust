#!/bin/bash
# Keep all credentials in the user's login keychain. Use a Developer ID
# Application identity for the app, its extensions and the outer disk image.
set -euo pipefail
cd "$(dirname "$0")/.."
team=$(printf '%s' "${1:-}")
profile=${2:-notepadrr}
if [[ ! "$team" =~ ^[A-Z0-9]{10}$ || ( $# -gt 2 && ( $# != 4 || $3 != --prepared-app ) ) ]]; then
    echo "Usage: scripts/notarize.sh TEAM_ID [KEYCHAIN_PROFILE [--prepared-app APP]]" >&2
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
if [[ -z "${NRR_ORDER:-}" && $# != 4 ]]; then
    echo "NRR_ORDER=1 is not set. This release keeps its functions in the order of the object files." >&2
fi
name=$(cat PRODUCT_NAME)
app="dist/gpui${NRR_ARCH:+-$NRR_ARCH}/$name.app"
if [[ $# == 4 ]]; then app=$4; fi
scripts/package-dmg.sh --developer-id "$identities" "$team" "${@:3}"
info="$app/Contents/Info.plist"
version=$(plutil -extract NRRReleaseVersion raw "$info")
build=$(plutil -extract CFBundleVersion raw "$info")
base="$name-$version-$build-$(lipo -archs "$app/Contents/MacOS/$name")"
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
file=$(basename "$final")
mv "$work/release.dmg" "$work/$file"
(cd "$work" && shasum -a 256 "$file" > "$file.sha256")
bash scripts/verify-release.sh "$work/$file" "$team"
mv "$work/$file" "$final"
mv "$work/$file.sha256" "$final.sha256"
echo "Notarized and verified: $final"
