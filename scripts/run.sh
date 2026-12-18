#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
app="$PWD/dist/$(cat PRODUCT_NAME).app"
[[ -d "$app" ]] || scripts/build.sh
open -a "$app" "$@"
