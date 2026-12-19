#!/usr/bin/env bash
set -euo pipefail
out_dir="${1:-dist}"
cargo build --release --locked --bin dotrm
target_dir="${CARGO_TARGET_DIR:-target}/release"
mkdir -p -- "$out_dir"
if [[ -f "$target_dir/dotrm.exe" ]]; then
    install -m 0755 -- "$target_dir/dotrm.exe" "$out_dir/dotrm.exe"
else
    install -m 0755 -- "$target_dir/dotrm" "$out_dir/dotrm"
fi
