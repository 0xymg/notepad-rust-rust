#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
# Use a project-local offline cache when provided. An explicit Cargo home wins.
if [[ -z "${CARGO_HOME:-}" && -d "$PWD/target/gpui-cargo/registry/index" ]]; then
    export CARGO_HOME="$PWD/target/gpui-cargo"
fi
export CARGO_NET_OFFLINE=true
export RSPAD_PARALLEL_METAL="${RSPAD_PARALLEL_METAL:-1}"
case "$RSPAD_PARALLEL_METAL" in
    0|1) ;;
    *) echo "RSPAD_PARALLEL_METAL must be 0 or 1" >&2; exit 1 ;;
esac
if [[ $(uname) == Darwin ]]; then
    export MACOSX_DEPLOYMENT_TARGET=14.0
    metal_bin=$(xcrun metal --version | sed -n 's/^InstalledDir: //p')
    export RSPAD_METAL="$metal_bin/metal"
    [[ -x "$RSPAD_METAL" ]] || { echo "Install the Metal toolchain." >&2; exit 1; }
fi
# Multiple cargo jobs can prepare the same workspace at once. Stage once
# under a lock and publish only a complete patch table to cargo.
python3 - <<'PY'
import fcntl
import os
from pathlib import Path
import runpy

stage = Path("target/gpui-compat")
stage.mkdir(parents=True, exist_ok=True)
with (stage / ".prepare.lock").open("a") as lock:
    fcntl.flock(lock, fcntl.LOCK_EX)
    os.environ["NRR_PATCH_CONFIG"] = "config.toml.new"
    for script in ("gpui-compat", "gpui-highlighter", "gpui-syntect", "gpui-views"):
        runpy.run_path(f"scripts/{script}.py")
    (stage / "config.toml.new").replace(stage / "config.toml")
PY
task=${1:-build}
if (($#)); then shift; fi
# cargo-clippy launches cargo again and only forwards options after the subcommand.
exec cargo "$task" --config "$PWD/target/gpui-compat/config.toml" --manifest-path gpui/Cargo.toml --release "$@"
