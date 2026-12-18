#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
name=$(cat PRODUCT_NAME)
if [[ "${1:-}" == "--standalone" ]]; then
  shift
  cp "dist/$name.app/Contents/MacOS/$name" target/next-ui
  mv target/next-ui target/release-ui
  cmp "dist/$name.app/Contents/MacOS/$name" target/release-ui
  export RSPAD_EXE=target/release-ui
fi
python3 scripts/test.py "$@"
