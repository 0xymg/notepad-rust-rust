#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
# Use a project-local offline cache when provided. An explicit Cargo home wins.
if [[ -z "${CARGO_HOME:-}" && -d "$PWD/target/gpui-cargo/registry/index" ]]; then
    export CARGO_HOME="$PWD/target/gpui-cargo"
fi
export MACOSX_DEPLOYMENT_TARGET=14.0 CARGO_NET_OFFLINE=true
export RSPAD_PARALLEL_METAL="${RSPAD_PARALLEL_METAL:-1}"
case "$RSPAD_PARALLEL_METAL" in
    0|1) ;;
    *) echo "RSPAD_PARALLEL_METAL must be 0 or 1" >&2; exit 1 ;;
esac
metal_bin=$(xcrun metal --version | sed -n 's/^InstalledDir: //p')
export RSPAD_METAL="$metal_bin/metal"
[[ -x "$RSPAD_METAL" ]] || { echo "Install the Metal toolchain." >&2; exit 1; }
python3 scripts/gpui-compat.py
python3 scripts/gpui-highlighter.py
python3 scripts/gpui-views.py
task=${1:-build}
if (($#)); then shift; fi
# cargo-clippy launches cargo again and only forwards options after the subcommand.
exec cargo "$task" --config "$PWD/target/gpui-compat/config.toml" --manifest-path gpui/Cargo.toml --release "$@"
