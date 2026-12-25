#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
stage=$(mktemp -d "$PWD/target/document-test-XXXXXX")
trap 'rm -rf "$stage"' EXIT
xcrun clang ${NRR_ARCH:+-arch "$NRR_ARCH"} -Os -Wall -Wextra -Werror -fobjc-arc -fblocks -mmacosx-version-min=14.0 \
    -framework CFNetwork -framework AppKit -framework Foundation -framework CoreText -framework CoreGraphics -framework PDFKit \
    mac/DocumentActionTests.m -o "$stage/DocumentActionTests"
"$stage/DocumentActionTests"
