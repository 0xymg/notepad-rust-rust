#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
# Point the tests at a verified copy of the app extracted from the candidate DMG.
app=${NRR_TEST_APP:-"dist/gpui/$(cat PRODUCT_NAME).app"}
exe="$app/Contents/MacOS/$(cat PRODUCT_NAME)"
version=$(plutil -extract NRRReleaseVersion raw "$app/Contents/Info.plist")
test "$version" = "$(awk -F '"' '/^version = "/ {print $2; exit}' gpui/Cargo.toml)"
test "$(plutil -extract CFBundleShortVersionString raw "$app/Contents/Info.plist")" = "${version%%-*}"
stage=$(mktemp -d "$PWD/target/cli-test-XXXXXX")
trap 'rm -rf "$stage"' EXIT
export HOME="$stage"
"$exe" --cli --install
cmd="$HOME/.local/bin/nrr"
test -L "$cmd"
test "$("$cmd" --version)" = "NotepadRR $version"
"$cmd" --help | grep -q 'LINE\[:COLUMN\]'
"$cmd" --install
expect_error() {
    if "$cmd" "$@" >"$stage/stdout" 2>"$stage/stderr"; then
        echo "Unexpected success for $*" >&2
        exit 1
    fi
    grep -q '^nrr: ' "$stage/stderr"
}
expect_error --goto 0 README.md
expect_error --session README.md
expect_error --log README.md LICENSE
expect_error --unknown
expect_error "$stage/missing.txt"
printf '\0' | expect_error -
test ! -e "$stage/missing.txt"
echo "CLI links, help, version, flags, missing files and binary stdin passed"
