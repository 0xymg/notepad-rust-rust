#!/bin/bash
set -euo pipefail
cd "$(dirname "$0")/.."
mkdir -p target/cache benchmarks
swiftc -O -whole-module-optimization -target arm64-apple-macosx14.0 -module-cache-path target/cache scripts/probe.swift -o target/probe
for mode in shell plain syntax; do
  for i in {1..5}; do
    echo "$mode $i"
    target/probe "$mode"
  done
done >benchmarks/probe.txt
